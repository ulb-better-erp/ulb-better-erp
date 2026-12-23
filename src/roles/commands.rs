//! Commands `core.roles.*` and `core.permissions.index`: one implementation
//! each, reachable through REST and MCP alike (`okf/architecture/registry.md`).
//! Every check runs here, on the server, against the tree and the caller's
//! grants loaded inside the call.

use std::collections::{BTreeMap, BTreeSet};

use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_core::org::OrgTree;
use ulb_core::org::roles::{self as rules, Actor};
use ulb_core::registry::CORE;

use super::{
    Role, RoleAssignment, RolePermission, actor, catalogue, keeping_administrator, permissions, permissions_of, refused,
};
use crate::models::User;
use crate::org::permissions::PEOPLE_VIEW;
use crate::org::{Sight, sight};
use crate::registry::{Call, Command, CommandFuture, Method};

/// A role as the commands show it.
#[derive(Debug, Serialize)]
pub struct RoleView {
    pub id: u64,
    pub org_unit_id: u64,
    pub name: String,
    pub permissions: Vec<String>,
}

/// An assignment as the commands show it.
#[derive(Debug, Serialize)]
pub struct AssignmentView {
    pub id: u64,
    pub role_id: u64,
    pub user_id: u64,
    pub user_name: String,
    pub org_unit_id: u64,
}

impl AssignmentView {
    fn new(assignment: &RoleAssignment, user_name: String) -> Self {
        Self {
            id: assignment.id,
            role_id: assignment.role_id,
            user_id: assignment.user_id,
            user_name,
            org_unit_id: assignment.org_unit_id,
        }
    }
}

fn to_json<T: Serialize>(value: &T) -> laravel::Result<Value> {
    serde_json::to_value(value).map_err(|error| laravel::abort_with(500, error.to_string()))
}

fn view(role: &Role, keys: &BTreeSet<String>) -> RoleView {
    RoleView {
        id: role.id,
        org_unit_id: role.org_unit_id,
        name: role.name.clone(),
        permissions: keys.iter().cloned().collect(),
    }
}

fn empty_schema() -> Value {
    json!({ "type": "object", "additionalProperties": false })
}

/// At most this many permission keys in one role: far above what the code
/// declares (test `a_role_can_hold_every_declared_permission`), and it bounds
/// the work of the `uniqueItems` check (#882).
const MAX_KEYS: u64 = 1000;

fn keys_schema() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "uniqueItems": true, "maxItems": MAX_KEYS })
}

/// Checks a role name (`422` when it breaks the rule). The caller trims
/// it first, so REST (which trims strings) and MCP agree.
fn check_name(name: Option<&str>) -> laravel::Result<()> {
    if name.is_some_and(|name| !rules::role_name_is_valid(name)) {
        laravel::abort!(
            422,
            "name must be 1 to 100 printable characters without leading or trailing spaces"
        );
    }
    Ok(())
}

/// Loads a role the caller can see, else `404`.
async fn visible_role(sight: &Sight, role_id: u64) -> laravel::Result<Role> {
    let role = Role::query().find(role_id).await?.or_abort(404)?;
    laravel::abort_unless(sight.can_see(role.org_unit_id), 404)?;
    Ok(role)
}

async fn name_taken(org_unit_id: u64, name: &str, except: Option<u64>) -> laravel::Result<bool> {
    let ids: Vec<u64> = Role::query()
        .filter(Role::org_unit_id.eq(org_unit_id) & Role::name.eq(name))
        .pluck(Role::id)
        .await?;
    Ok(ids.into_iter().any(|id| Some(id) != except))
}

async fn store_keys(role_id: u64, keys: &BTreeSet<String>) -> laravel::Result<()> {
    RolePermission::query()
        .filter(RolePermission::role_id.eq(role_id))
        .delete()
        .await?;
    for key in keys {
        create!(RolePermission {
            role_id: role_id,
            permission: key
        })
        .await?;
    }
    Ok(())
}

// --- core.permissions.index -------------------------------------------------

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.permissions.index",
        method: Method::Get,
        path: "/api/permissions",
        status: 200,
        description: "Lists every permission key the code declares, with what it allows and whether only \
            roles of the root unit may hold it. Readable by every signed-in account.",
        input_schema: empty_schema,
        run: permissions_index,
    }
}

fn permissions_index(_call: Call) -> CommandFuture {
    Box::pin(async move {
        let list: Vec<Value> = permissions()
            .into_iter()
            .map(|entry| json!({ "key": entry.key, "root_only": entry.root_only, "description": entry.description }))
            .collect();
        Ok(Value::Array(list))
    })
}

// --- core.roles.index ------------------------------------------------------

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.index",
        method: Method::Get,
        path: "/api/roles",
        status: 200,
        description: "Lists the roles owned by units the caller can see, with their permission keys.",
        input_schema: empty_schema,
        run: roles_index,
    }
}

fn roles_index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = sight(call.user.id).await?;
        let roles: Vec<Role> = Role::query()
            .order_by(Role::id)
            .get()
            .await?
            .into_iter()
            .filter(|role| sight.can_see(role.org_unit_id))
            .collect();
        let keys = super::permissions_by_role(roles.iter().map(|role| role.id).collect()).await?;
        let views: Vec<RoleView> = roles
            .iter()
            .map(|role| view(role, keys.get(&role.id).unwrap_or(&BTreeSet::new())))
            .collect();
        to_json(&views)
    })
}

// --- core.roles.store ------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewRole {
    org_unit_id: u64,
    name: String,
    permissions: Vec<String>,
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.store",
        method: Method::Post,
        path: "/api/roles",
        status: 201,
        description: "Creates a role owned by a unit, usable for that unit and below. Needs \
            core.roles.manage there and every permission the role gets (nobody hands out more than they hold).",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "org_unit_id": { "type": "integer" },
                "name": { "type": "string", "minLength": 1, "maxLength": 100 },
                "permissions": keys_schema(),
            },
            "required": ["org_unit_id", "name", "permissions"],
            "additionalProperties": false,
        }),
        run: roles_store,
    }
}

fn roles_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let mut input: NewRole = call.input()?;
        input.name = input.name.trim().to_owned();
        check_name(Some(&input.name))?;
        let keys: BTreeSet<String> = input.permissions.into_iter().collect();
        let user_id = call.user.id;
        let role = crate::org::locked(async || {
            let sight = sight(user_id).await?;
            let tree = &sight.tree;
            let actor = actor(user_id).await?;
            laravel::abort_unless(sight.can_see(input.org_unit_id), 404)?;
            actor
                .check_define(tree, &catalogue()?, input.org_unit_id, &keys)
                .map_err(|error| refused(&error))?;
            laravel::abort_if(name_taken(input.org_unit_id, &input.name, None).await?, 409)?;
            let role = create!(Role {
                org_unit_id: input.org_unit_id,
                name: input.name
            })
            .await?;
            store_keys(role.id, &keys).await?;
            Ok(role)
        })
        .await?;
        to_json(&view(&role, &keys))
    })
}

// --- core.roles.update -----------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditRole {
    role: u64,
    name: Option<String>,
    permissions: Option<Vec<String>>,
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.update",
        method: Method::Patch,
        path: "/api/roles/{role}",
        status: 200,
        description: "Renames a role or replaces its permission keys. Needs core.roles.manage on the owner unit \
            and every key the role holds before and after; refused when no administrator would remain.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "role": { "type": "integer" },
                "name": { "type": "string", "minLength": 1, "maxLength": 100 },
                "permissions": keys_schema(),
            },
            "required": ["role"],
            "additionalProperties": false,
        }),
        run: roles_update,
    }
}

fn roles_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let mut input: EditRole = call.input()?;
        input.name = input.name.map(|name| name.trim().to_owned());
        check_name(input.name.as_deref())?;
        let after: Option<BTreeSet<String>> = input.permissions.map(|keys| keys.into_iter().collect());
        let user_id = call.user.id;
        let (role, keys) = keeping_administrator(async |_tree: &OrgTree| {
            let sight = sight(user_id).await?;
            let tree = &sight.tree;
            let actor = actor(user_id).await?;
            let mut role = visible_role(&sight, input.role).await?;
            let before = permissions_of(role.id).await?;
            let after = after.unwrap_or_else(|| before.clone());
            actor
                .check_change(tree, &catalogue()?, role.org_unit_id, &before, &after)
                .map_err(|error| refused(&error))?;
            if let Some(name) = &input.name {
                laravel::abort_if(name_taken(role.org_unit_id, name, Some(role.id)).await?, 409)?;
                update!(role { name: name }).await?;
            }
            if after != before {
                store_keys(role.id, &after).await?;
            }
            Ok((role, after))
        })
        .await?;
        to_json(&view(&role, &keys))
    })
}

// --- core.roles.destroy ----------------------------------------------------

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.destroy",
        method: Method::Delete,
        path: "/api/roles/{role}",
        status: 200,
        description: "Deletes a role that nobody holds any more (409 otherwise). Needs core.roles.manage on the \
            owner unit and every key of the role.",
        input_schema: || json!({
            "type": "object",
            "properties": { "role": { "type": "integer" } },
            "required": ["role"],
            "additionalProperties": false,
        }),
        run: roles_destroy,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleRef {
    role: u64,
}

fn roles_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: RoleRef = call.input()?;
        let user_id = call.user.id;
        let id = crate::org::locked(async || {
            let sight = sight(user_id).await?;
            let tree = &sight.tree;
            let actor = actor(user_id).await?;
            let role = visible_role(&sight, input.role).await?;
            let keys = permissions_of(role.id).await?;
            actor
                .check_change(tree, &catalogue()?, role.org_unit_id, &keys, &BTreeSet::new())
                .map_err(|error| refused(&error))?;
            let held = RoleAssignment::query()
                .filter(RoleAssignment::role_id.eq(role.id))
                .count()
                .await?;
            if held > 0 {
                laravel::abort!(409, "the role is still assigned; revoke its assignments first");
            }
            let id = role.id;
            role.delete().await?;
            Ok(id)
        })
        .await?;
        Ok(json!({ "id": id, "deleted": true }))
    })
}

// --- core.roles.assignments.index ------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignmentFilter {
    org_unit_id: Option<u64>,
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.assignments.index",
        method: Method::Get,
        path: "/api/role-assignments",
        status: 200,
        description: "Lists who holds which role for which unit: the caller's own assignments, and those in units \
            where the caller holds core.roles.assign and org.people.view. Optional filter org_unit_id (exactly that unit).",
        input_schema: || json!({
            "type": "object",
            "properties": { "org_unit_id": { "type": "integer" } },
            "additionalProperties": false,
        }),
        run: assignments_index,
    }
}

/// Whether the caller may see this assignment: their own, or one in a unit
/// where they assign roles and see persons. The right to assign alone does
/// not show the people of the teams below (RCH-02).
pub fn may_see_assignment(
    sight: &Sight,
    actor: &Actor,
    viewer_id: u64,
    assignment: &RoleAssignment,
    role_unit: u64,
) -> bool {
    // An assignment at a hidden unit, or of a role of one, is hidden even to
    // its holder (#600).
    !sight.is_hidden(assignment.org_unit_id)
        && !sight.is_hidden(role_unit)
        && (assignment.user_id == viewer_id
            || (actor.holds(&sight.tree, rules::ROLES_ASSIGN, assignment.org_unit_id)
                && actor.holds(&sight.tree, PEOPLE_VIEW, assignment.org_unit_id)))
}

fn assignments_index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let filter: AssignmentFilter = call.input()?;
        let sight = sight(call.user.id).await?;
        let actor = actor(call.user.id).await?;
        let role_units: BTreeMap<u64, u64> = Role::all()
            .await?
            .into_iter()
            .map(|role| (role.id, role.org_unit_id))
            .collect();
        let mut query = RoleAssignment::query().order_by(RoleAssignment::id);
        if let Some(unit) = filter.org_unit_id {
            query = query.filter(RoleAssignment::org_unit_id.eq(unit));
        }
        let visible: Vec<RoleAssignment> = query
            .get()
            .await?
            .into_iter()
            .filter(|assignment| {
                role_units
                    .get(&assignment.role_id)
                    .is_some_and(|unit| may_see_assignment(&sight, &actor, call.user.id, assignment, *unit))
            })
            .collect();
        let names = user_names(visible.iter().map(|a| a.user_id).collect()).await?;
        let views: Vec<AssignmentView> = visible
            .into_iter()
            .map(|a| AssignmentView::new(&a, names.get(&a.user_id).cloned().unwrap_or_default()))
            .collect();
        to_json(&views)
    })
}

async fn user_names(ids: BTreeSet<u64>) -> laravel::Result<BTreeMap<u64, String>> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok(User::query()
        .filter(User::id.is_in(ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect())
}

// --- core.roles.assign -----------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewAssignment {
    role_id: u64,
    user_id: u64,
    org_unit_id: u64,
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.assign",
        method: Method::Post,
        path: "/api/role-assignments",
        status: 201,
        description: "Gives a person a role for a unit and everything below it. Needs core.roles.assign there and \
            every key of the role; the role must belong to that unit or one above, and the person must see the unit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "role_id": { "type": "integer" },
                "user_id": { "type": "integer" },
                "org_unit_id": { "type": "integer" },
            },
            "required": ["role_id", "user_id", "org_unit_id"],
            "additionalProperties": false,
        }),
        run: assign,
    }
}

fn assign(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: NewAssignment = call.input()?;
        let user_id = call.user.id;
        let assignment = crate::org::locked(async || {
            let sight = sight(user_id).await?;
            let tree = &sight.tree;
            let actor = actor(user_id).await?;
            let role = visible_role(&sight, input.role_id).await?;
            laravel::abort_unless(sight.can_see(input.org_unit_id), 404)?;
            let keys = permissions_of(role.id).await?;
            // Rights first, so a caller without them learns nothing about
            // the person; an unknown account answers like one that cannot
            // see the unit, so account ids cannot be enumerated.
            actor
                .check_assignment_rights(tree, role.org_unit_id, &keys, input.org_unit_id)
                .map_err(|error| refused(&error))?;
            super::check_power(&actor, tree, role.id, input.org_unit_id).await?;
            let assignee = User::query().find(input.user_id).await?;
            let assignee_units = match &assignee {
                Some(assignee) => crate::org::units_of(assignee.id).await?,
                None => Vec::new(),
            };
            rules::check_assignee(tree, input.org_unit_id, &assignee_units).map_err(|error| refused(&error))?;
            let assignee = assignee.or_abort(422)?;
            let existing = RoleAssignment::query()
                .filter(
                    RoleAssignment::role_id.eq(role.id)
                        & RoleAssignment::user_id.eq(assignee.id)
                        & RoleAssignment::org_unit_id.eq(input.org_unit_id),
                )
                .count()
                .await?;
            laravel::abort_if(existing > 0, 409)?;
            let assignment = create!(RoleAssignment {
                role_id: role.id,
                user_id: assignee.id,
                org_unit_id: input.org_unit_id
            })
            .await?;
            Ok(AssignmentView::new(&assignment, assignee.name))
        })
        .await?;
        to_json(&assignment)
    })
}

// --- core.roles.revoke -----------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignmentRef {
    assignment: u64,
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "core.roles.revoke",
        method: Method::Delete,
        path: "/api/role-assignments/{assignment}",
        status: 200,
        description: "Takes a role away again. Needs the same rights as giving it; refused (409) when no \
            administrator of the organisation would remain.",
        input_schema: || json!({
            "type": "object",
            "properties": { "assignment": { "type": "integer" } },
            "required": ["assignment"],
            "additionalProperties": false,
        }),
        run: revoke,
    }
}

fn revoke(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: AssignmentRef = call.input()?;
        let user_id = call.user.id;
        let id = keeping_administrator(async |_tree: &OrgTree| {
            let sight = sight(user_id).await?;
            let tree = &sight.tree;
            let actor = actor(user_id).await?;
            let assignment = RoleAssignment::query().find(input.assignment).await?.or_abort(404)?;
            let role = Role::query().find(assignment.role_id).await?.or_abort(404)?;
            // Hidden like the list: an assignment the caller may not see is 404.
            laravel::abort_unless(
                may_see_assignment(&sight, &actor, user_id, &assignment, role.org_unit_id),
                404,
            )?;
            actor
                .check_assignment_rights(
                    tree,
                    role.org_unit_id,
                    &permissions_of(role.id).await?,
                    assignment.org_unit_id,
                )
                .map_err(|error| refused(&error))?;
            super::check_power(&actor, tree, role.id, assignment.org_unit_id).await?;
            let id = assignment.id;
            assignment.delete().await?;
            Ok(id)
        })
        .await?;
        Ok(json!({ "id": id, "deleted": true }))
    })
}
