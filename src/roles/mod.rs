//! Roles defined at run time and assigned per organisation unit (#9,
//! RCH-01, RCH-02, ANF-04).
//!
//! The rules are pure and live in the core (`ulb_core::org::roles`); this module
//! stores roles, their permissions and assignments, builds the caller's
//! [`Actor`] per request and offers the commands `core.roles.*` through the
//! registry (REST and MCP alike). Decisions: `okf/architecture/roles.md`.
//!
//! Code declares a permission where it checks it, with
//! `inventory::submit! { PermissionEntry { .. } }`; no shared list names
//! them.

mod commands;
mod console;
mod demo;

pub use console::{ADMINISTRATION, LEAD, give_root_role};
mod models;

use std::collections::{BTreeMap, BTreeSet};

use ulb_core::org::roles::{self as rules, Actor, Catalogue, Grant, Permission, RoleError};
use ulb_core::org::{OrgTree, UnitId};
use ulb_core::{Classified, InformationClass};

pub use models::{Role, RoleAssignment, RolePermission};

// Information classes of the models (`cargo xtask check-classes`); here, not
// in `models.rs`, so that file stays model-only for the coverage gate.
/// Roles are part of the organisation's set-up: intranet data [D].
impl Classified for Role {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Which keys a role holds: configuration, intranet data [D].
impl Classified for RolePermission {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Who holds which role where is directory data like membership (V2), not
/// personnel data [D]; the commands still show it only to people with a
/// right in the scope.
impl Classified for RoleAssignment {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A permission declared by the code that checks it.
#[derive(Debug)]
pub struct PermissionEntry {
    /// Key, such as `org.members.manage`.
    pub key: &'static str,
    /// Only roles owned by the root may contain it.
    pub root_only: bool,
    /// What it allows, for people and models choosing a role's keys.
    pub description: &'static str,
}

inventory::collect!(PermissionEntry);

inventory::submit! {
    PermissionEntry {
        key: rules::ROLES_MANAGE,
        root_only: false,
        description: "Create, rename, change and delete roles owned by units in the scope.",
    }
}

inventory::submit! {
    PermissionEntry {
        key: rules::ROLES_ASSIGN,
        root_only: false,
        description: "Assign roles to people and revoke them for units in the scope.",
    }
}

/// Every declared permission, sorted by key.
#[must_use]
pub fn permissions() -> Vec<&'static PermissionEntry> {
    let mut all: Vec<&'static PermissionEntry> = inventory::iter::<PermissionEntry>.into_iter().collect();
    all.sort_by_key(|entry| entry.key);
    all
}

/// The checked catalogue of every declared permission.
///
/// # Errors
///
/// A server error for an invalid or duplicate key; the test
/// `the_declared_permissions_form_a_catalogue` keeps that out of `main`.
pub fn catalogue() -> laravel::Result<Catalogue> {
    Catalogue::new(permissions().into_iter().map(|entry| Permission {
        key: entry.key,
        root_only: entry.root_only,
    }))
    .map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// What `user_id` may do: their units and grants.
///
/// # Errors
///
/// A database error.
pub async fn actor(user_id: u64) -> laravel::Result<Actor> {
    let units = crate::org::units_of(user_id).await?;
    let assignments = RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(user_id))
        .order_by(RoleAssignment::id)
        .get()
        .await?;
    let role_ids: BTreeSet<u64> = assignments.iter().map(|a| a.role_id).collect();
    let (owners, keys) = roles_with_permissions(role_ids).await?;
    let grants = assignments
        .iter()
        .filter_map(|assignment| {
            Some(Grant {
                scope: assignment.org_unit_id,
                owner: *owners.get(&assignment.role_id)?,
                permissions: keys.get(&assignment.role_id).cloned().unwrap_or_default(),
            })
        })
        .collect();
    Ok(Actor { units, grants })
}

/// Owner unit and permission keys of each role.
async fn roles_with_permissions(
    role_ids: BTreeSet<u64>,
) -> laravel::Result<(BTreeMap<u64, UnitId>, BTreeMap<u64, BTreeSet<String>>)> {
    if role_ids.is_empty() {
        return Ok((BTreeMap::new(), BTreeMap::new()));
    }
    let owners = Role::query()
        .filter(Role::id.is_in(role_ids.iter().copied().collect::<Vec<_>>()))
        .get()
        .await?
        .into_iter()
        .map(|role| (role.id, role.org_unit_id))
        .collect();
    Ok((owners, permissions_by_role(role_ids).await?))
}

/// The permission keys of each of the roles.
///
/// # Errors
///
/// A database error.
pub async fn permissions_by_role(role_ids: BTreeSet<u64>) -> laravel::Result<BTreeMap<u64, BTreeSet<String>>> {
    let mut keys: BTreeMap<u64, BTreeSet<String>> = BTreeMap::new();
    if role_ids.is_empty() {
        return Ok(keys);
    }
    for row in RolePermission::query()
        .filter(RolePermission::role_id.is_in(role_ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?
    {
        keys.entry(row.role_id).or_default().insert(row.permission);
    }
    Ok(keys)
}

/// The permission keys of one role.
///
/// # Errors
///
/// A database error.
pub async fn permissions_of(role_id: u64) -> laravel::Result<BTreeSet<String>> {
    let keys: Vec<String> = RolePermission::query()
        .filter(RolePermission::role_id.eq(role_id))
        .pluck(RolePermission::permission)
        .await?;
    Ok(keys.into_iter().collect())
}

/// Requires `permission` on `unit` for `user_id`: `404` when the unit is
/// invisible to them (another institute does not learn it exists), `403`
/// when it is visible but the permission is missing. Every check of a
/// command or page goes through here or [`Actor::holds`].
///
/// # Errors
///
/// The refusal, or a database error.
pub async fn require(user_id: u64, tree: &OrgTree, permission: &str, unit: UnitId) -> laravel::Result<Actor> {
    let actor = actor(user_id).await?;
    laravel::abort_unless(tree.can_see(&actor.units, unit), 404)?;
    actor.require(tree, permission, unit).map_err(|error| refused(&error))?;
    Ok(actor)
}

/// Whether some user still administers the organisation (rule 4).
///
/// # Errors
///
/// A database error.
pub async fn has_administrator(tree: &OrgTree) -> laravel::Result<bool> {
    let Some(root) = tree.root() else {
        return Ok(false);
    };
    let users: BTreeSet<u64> = RoleAssignment::query()
        .filter(RoleAssignment::org_unit_id.eq(root))
        .pluck(RoleAssignment::user_id)
        .await?
        .into_iter()
        .collect();
    let mut actors = Vec::new();
    for user in users {
        actors.push(actor(user).await?);
    }
    Ok(rules::check_administrator_left(tree, &actors).is_ok())
}

/// Runs a change that may remove administrators (revoking or changing a
/// role; removing a member once the organisation commands use it) under the organisation write lock,
/// and rolls it back when it would leave the organisation without one. If
/// there was none before (fresh install before `roles:bootstrap`), the
/// change does not make it worse and goes through.
///
/// # Errors
///
/// `409` [`RoleError::LastAdministrator`], or the change's own error.
pub async fn keeping_administrator<T: Send>(
    change: impl AsyncFnOnce(&OrgTree) -> laravel::Result<T> + Send,
) -> laravel::Result<T> {
    crate::org::locked(async || {
        let tree = crate::org::load_tree().await?;
        let before = has_administrator(&tree).await?;
        let value = change(&tree).await?;
        if before && !has_administrator(&tree).await? {
            return Err(refused(&RoleError::LastAdministrator));
        }
        Ok(value)
    })
    .await
}

/// What a [`PowerByRole`] hook returns: for each place where the role
/// decides something, the unit that set it up (`None`: the root, for a
/// power that holds everywhere).
pub type PowerFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<Vec<Option<UnitId>>>> + Send>>;

/// A table in which holding a role itself decides, not one of its keys
/// (an approval rule names the role whose holders approve). "Nobody hands
/// out more than they hold" compares keys, so it does not see this power:
/// whoever assigns such a role must hold [`rules::ROLES_ASSIGN`] at the
/// unit that set the power up, not only where the role is given (#993).
/// Lives next to the table's code, registered with `inventory::submit!`;
/// `tests/roles_power.rs` fails for a table with a role column that
/// declares none.
#[derive(Debug)]
pub struct PowerByRole {
    /// The table whose rows name a role.
    pub table: &'static str,
    /// The units that set up a power of the role.
    pub anchors: fn(u64) -> PowerFuture,
}

inventory::collect!(PowerByRole);

/// The tables declared as [`PowerByRole`].
#[must_use]
pub fn power_tables() -> BTreeSet<&'static str> {
    inventory::iter::<PowerByRole>
        .into_iter()
        .map(|power| power.table)
        .collect()
}

/// Refuses an assignment of `role_id` at `scope` that would make someone a
/// holder of a power the `actor` does not stand above: for every unit
/// that set up a power of the role and lies at or below `scope` (a role
/// takes effect downwards), and for the root when the power holds
/// everywhere, the actor holds [`rules::ROLES_ASSIGN`] there.
///
/// # Errors
///
/// `403` [`RoleError::Forbidden`], or a database error.
pub async fn check_power(actor: &Actor, tree: &OrgTree, role_id: u64, scope: UnitId) -> laravel::Result<()> {
    for power in inventory::iter::<PowerByRole> {
        for anchor in (power.anchors)(role_id).await? {
            // A power of the root (`None`) holds wherever the role is
            // given; one of a unit only where the role reaches that unit.
            let unit = match anchor {
                Some(unit) if tree.is_within(unit, scope) => unit,
                Some(_) => continue,
                None => match tree.root() {
                    Some(root) => root,
                    None => continue,
                },
            };
            actor
                .require(tree, rules::ROLES_ASSIGN, unit)
                .map_err(|error| refused(&error))?;
        }
    }
    Ok(())
}

/// The HTTP answer for a refused change.
pub fn refused(error: &RoleError) -> laravel::Error {
    let status = match error {
        RoleError::Forbidden(_) | RoleError::Escalation(_) => 403,
        RoleError::LastAdministrator => 409,
        RoleError::InvalidPermissionKey(_) | RoleError::DuplicatePermission(_) => 500,
        RoleError::UnknownPermission(_)
        | RoleError::RootOnly(_)
        | RoleError::OutsideOwner { .. }
        | RoleError::AssigneeCannotSee(_) => 422,
    };
    laravel::abort_with(status, error.to_string())
}
