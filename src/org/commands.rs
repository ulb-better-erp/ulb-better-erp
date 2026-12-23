//! The organisation's commands (#119): each is one REST route under
//! `/api/org` and one MCP tool with the same checks (`can_see` -> 404,
//! `can_manage` -> 403), registered with the registry of #13.

use serde_json::{Value, json};

use super::handlers::{self, EditUnit, NewKind, NewMember, NewShare, NewUnit};
use super::permissions::MEMBERS_MANAGE;
use super::{OrgUnit, OrgUnitShare, require_key};
use crate::models::User;
use crate::registry::{Call, Command, CommandFuture, Method, to_json};

const CORE: &str = ulb_core::registry::CORE;

/// An object schema with `properties` and `required`.
fn schema(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

fn none() -> Value {
    json!({ "type": "object" })
}

fn id() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn unit() -> Value {
    schema(json!({ "org_unit": id() }), &["org_unit"])
}

/// The unit of the call; `404` also for a unit hidden by a flag
/// "möglicherweise V4" (#116).
async fn load_unit(call: &Call) -> laravel::Result<OrgUnit> {
    super::require_unit(call.user.id, call.id("org_unit")?).await
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.kinds.index", method: Method::Get, path: "/api/org/kinds", status: 200,
        description: "Lists the levels of the organisation (directorate, division, team, institute ...).",
        input_schema: none, run: kinds_index,
    }
}
fn kinds_index(_call: Call) -> CommandFuture {
    Box::pin(async move { to_json(handlers::kinds_index().await?) })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.kinds.store", method: Method::Post, path: "/api/org/kinds", status: 201,
        description: "Adds a level. Needs org.kinds.manage at the root.",
        input_schema: || schema(json!({
            "key": { "type": "string", "pattern": "^[a-z0-9-]{4,32}$" },
            "label": { "type": "string", "maxLength": 255 },
            "isolated": { "type": "boolean" },
            "owns_services": { "type": "boolean" },
        }), &["key", "label", "isolated", "owns_services"]),
        run: kinds_store,
    }
}
fn kinds_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: NewKind = call.valid().await?;
        to_json(handlers::kinds_store(call.user, input).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.units.index", method: Method::Get, path: "/api/org/units", status: 200,
        description: "Lists every unit of the organisation chart (readable by every signed-in account).",
        input_schema: none, run: units_index,
    }
}
fn units_index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let units = handlers::units_index().await?;
        // Units flagged "möglicherweise V4" and their subtrees are hidden (#116).
        let hidden = super::hidden_by_flag(call.user.id).await?;
        to_json(
            units
                .into_iter()
                .filter(|unit| !hidden.contains(&unit.id))
                .collect::<Vec<_>>(),
        )
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.units.store", method: Method::Post, path: "/api/org/units", status: 201,
        description: "Creates a unit below a parent. Needs org.units.manage there, and org.units.isolate for an isolated level (an institute).",
        input_schema: || schema(json!({
            "parent_id": id(), "kind_id": id(), "name": { "type": "string", "maxLength": 255 },
        }), &["parent_id", "kind_id", "name"]),
        run: units_store,
    }
}
fn units_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        // A hidden parent fails the `exists` rule like an unknown one.
        let input: NewUnit = super::valid_as_seen(&call, &["parent_id"]).await?;
        to_json(handlers::units_store(call.user, input).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.units.show", method: Method::Get, path: "/api/org/units/{org_unit}", status: 200,
        description: "Shows one unit.",
        input_schema: unit, run: units_show,
    }
}
fn units_show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(load_unit(&call).await?) })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.units.update", method: Method::Patch, path: "/api/org/units/{org_unit}", status: 200,
        description: "Renames or moves a unit. Needs org.units.manage on the unit and on the new parent (plus org.units.isolate to move an institute).",
        input_schema: || schema(json!({
            "org_unit": id(), "name": { "type": "string", "maxLength": 255 }, "parent_id": id(),
        }), &["org_unit"]),
        run: units_update,
    }
}
fn units_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let org_unit = load_unit(&call).await?;
        let input: EditUnit = super::valid_as_seen(&call, &["parent_id"]).await?;
        to_json(handlers::units_update(call.user, org_unit, input).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.units.destroy", method: Method::Delete, path: "/api/org/units/{org_unit}", status: 204,
        description: "Deletes a unit without sub-units, members or releases; never the root. Needs org.units.manage.",
        input_schema: unit, run: units_destroy,
    }
}
fn units_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let org_unit = load_unit(&call).await?;
        handlers::units_destroy(call.user, org_unit).await?;
        Ok(Value::Null)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.members.index", method: Method::Get, path: "/api/org/units/{org_unit}/members",
        status: 200, description: "Lists the members of a unit: for its own members and holders of org.people.view there (RCH-02), else 404.",
        input_schema: unit, run: members_index,
    }
}
fn members_index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let org_unit = load_unit(&call).await?;
        to_json(handlers::members_index(call.user, org_unit).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.members.store", method: Method::Post, path: "/api/org/units/{org_unit}/members",
        status: 201, description: "Adds a member to a unit. Needs org.members.manage. Membership gives sight and lets a member flag the unit as possibly V4; other rights come from roles.",
        input_schema: || schema(json!({
            "org_unit": id(), "user_id": id(),
        }), &["org_unit", "user_id"]),
        run: members_store,
    }
}
fn members_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let org_unit = load_unit(&call).await?;
        // Rights before the input's `exists(User::id)` rule: otherwise a
        // caller without rights tells known from unknown account ids by
        // 422 versus 403 (security audit 2026-12-09).
        require_key(call.user.id, MEMBERS_MANAGE, org_unit.id).await?;
        let input: NewMember = call.valid().await?;
        to_json(handlers::members_store(call.user, org_unit, input).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.members.destroy", method: Method::Delete,
        path: "/api/org/units/{org_unit}/members/{user}", status: 204,
        description: "Removes a member from a unit. Needs org.members.manage; 409 if it would remove the last administrator.",
        input_schema: || schema(json!({ "org_unit": id(), "user": id() }), &["org_unit", "user"]),
        run: members_destroy,
    }
}
fn members_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let org_unit = load_unit(&call).await?;
        // Rights before the lookup, so an unknown account id answers 403
        // like a known one (security audit 2026-12-09).
        require_key(call.user.id, MEMBERS_MANAGE, org_unit.id).await?;
        let user = User::find_or_fail(call.id("user")?).await?;
        handlers::members_destroy(call.user, org_unit, user).await?;
        Ok(Value::Null)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.shares.index", method: Method::Get, path: "/api/org/shares", status: 200,
        description: "Lists the releases whose data the caller can see.",
        input_schema: none, run: shares_index,
    }
}
fn shares_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(handlers::shares_index(call.user).await?) })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.shares.store", method: Method::Post, path: "/api/org/shares", status: 201,
        description: "Releases a unit's data to another unit. Needs org.shares.manage on the releasing unit.",
        input_schema: || schema(json!({ "from_unit_id": id(), "to_unit_id": id() }), &["from_unit_id", "to_unit_id"]),
        run: shares_store,
    }
}
fn shares_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: NewShare = super::valid_as_seen(&call, &["from_unit_id", "to_unit_id"]).await?;
        to_json(handlers::shares_store(call.user, input).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "org.shares.destroy", method: Method::Delete, path: "/api/org/shares/{org_unit_share}",
        status: 204, description: "Withdraws a release. Needs org.shares.manage on the releasing unit.",
        input_schema: || schema(json!({ "org_unit_share": id() }), &["org_unit_share"]),
        run: shares_destroy,
    }
}
fn shares_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let id = call.id("org_unit_share")?;
        // A release of a hidden unit is hidden with it: the same answer, down
        // to the text, as for a release that does not exist.
        let hidden = super::hidden_by_flag(call.user.id).await?;
        let share = OrgUnitShare::find(id)
            .await?
            .filter(|share| !hidden.contains(&share.from_unit_id) && !hidden.contains(&share.to_unit_id))
            .ok_or_else(|| {
                laravel::abort_with(
                    404,
                    format!("No query results for model `OrgUnitShare` with the key `{id}`."),
                )
            })?;
        handlers::shares_destroy(call.user, share).await?;
        Ok(Value::Null)
    })
}
