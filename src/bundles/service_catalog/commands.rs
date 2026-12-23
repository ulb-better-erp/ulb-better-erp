//! The commands of the bundle `service-catalog`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`).

use serde_json::{Map, Value, json};

use super::{KEY, create, definition, detail, find, health, ready, register, rework, update};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn values_property() -> Value {
    json!({
        "type": "object",
        "description": "Values keyed by the API labels of the core data set 2.4 (service_catalog.fields), such as \
            name, shortDescription, visibilityLevel; null or an empty value clears a field",
    })
}

fn service_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "The service's number: SV-7 is 7" })
}

fn service_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "service": service_property() },
        "required": ["service"],
        "additionalProperties": false,
    })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "owner_unit_id": { "type": "integer", "minimum": 1, "description": "The unit that looks after the service" },
            "values": values_property(),
            "product_owner": {
                "type": "integer", "minimum": 1,
                "description": "The account that owns the service (SLC-09.1); the caller if left out",
            },
        },
        "required": ["owner_unit_id", "values"],
        "additionalProperties": false,
    })
}

fn update_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "service": service_property(), "values": values_property() },
        "required": ["service", "values"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.fields", method: Method::Get, path: "/api/service-fields", status: 200,
        description: "The field table of the core data set 2.4: element, section, API label, German label, type, \
            list values, help text and the decision point from which a field is mandatory (0 = a new draft).",
        input_schema: no_input, run: run_fields,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.fields", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.fields", reason: "the field table of the core data set, no account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.index", method: Method::Get, path: "/api/services", status: 200,
        description: "The service register: every service the caller may read by its visibility (privat: same \
            institution as the unit that looks after it; lokal and öffentlich: every account in a unit), with \
            Service-ID, name, short description, phase, status and unit.",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.index", reason: "services name units and functions, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.show", method: Method::Get, path: "/api/services/{service}",
        status: 200,
        description: "One service: its record keyed by the API labels of the core data set 2.4 (id is the \
            Service-ID, realizationStatus follows from the phase), the next decision point and the fields it still \
            needs. 404 if the caller may not read it.",
        input_schema: service_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.show", space: SpaceOf::Object(no_space_of_service) } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.show", reason: "services name units and functions, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.store", method: Method::Post, path: "/api/services", status: 201,
        description: "Creates a service draft in phase Idee, looked after by owner_unit_id (a unit whose kind owns \
            services). values need name and shortDescription; visibilityLevel defaults to privat. The \
            product owner is the caller unless product_owner names a person they see. Needs \
            service_catalog.manage on the unit.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.store", space: SpaceOf::Object(no_space_of_unit) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.update", method: Method::Put, path: "/api/services/{service}",
        status: 200,
        description: "Changes the fields values names; the others stay. Refuses to empty a field the draft needed \
            at a decision point it already passed. Needs service_catalog.manage on the unit that looks after it.",
        input_schema: update_schema, run: run_update,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.update", space: SpaceOf::Object(no_space_of_service) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.ready", method: Method::Post, path: "/api/services/{service}/ready",
        status: 200,
        description: "Marks a draft ready for its next decision point (sub-column bereit). 422 lists the fields \
            the point still needs. The decision point is then approved through approvals.approve on SV-<id> by \
            someone who did not write the draft; the last approval moves it to the next phase. Needs \
            service_catalog.manage on the unit that looks after it.",
        input_schema: service_schema, run: run_ready,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.ready", space: SpaceOf::Object(no_space_of_service) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.rework", method: Method::Post, path: "/api/services/{service}/rework",
        status: 200,
        description: "Sends a ready draft back to work (sub-column in Arbeit); approvals given so far are \
            withdrawn. Needs service_catalog.manage on the unit that looks after it.",
        input_schema: service_schema, run: run_rework,
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.rework", space: SpaceOf::Object(no_space_of_service) } }

fn health_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "service": service_property(),
            "indicators": {
                "type": "array",
                "maxItems": 20,
                "description": "The whole set; an indicator left out is gone. Each: key (a-z, 0-9, _), label \
                    (German), value (number), unit (optional), target (optional number), direction (higher or \
                    lower: which side of the target is good; higher unless given)",
                "items": { "type": "object" },
            },
        },
        "required": ["service", "indicators"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.health.show", method: Method::Get,
        path: "/api/services/{service}/health", status: 200,
        description: "The health metrics of a service: each indicator with value, target and whether it is on \
            target. Only for holders of service_catalog.health on the unit that looks after it (403 otherwise, \
            404 if the caller may not read the service).",
        input_schema: service_schema, run: run_health,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.health.show", space: SpaceOf::Object(no_space_of_service) }
}
inventory::submit! {
    ShowsNoPersons {
        command: "service_catalog.health.show",
        reason: "indicators of a service; who recorded them is not sent",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.health.record", method: Method::Put,
        path: "/api/services/{service}/health", status: 200,
        description: "Records the whole set of health metrics of a service (an indicator left out is gone). Needs \
            service_catalog.manage and service_catalog.health on the unit that looks after it.",
        input_schema: health_schema, run: run_record_health,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.health.record", space: SpaceOf::Object(no_space_of_service) }
}

/// Services lie in no space; a service the caller may not read answers
/// `404` before the switch check, so a switched-off catalog does not tell
/// which services exist.
pub(super) fn no_space_of_service(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        find(call.user.id, call.id("service")?).await?;
        Ok(None)
    })
}

/// A new draft lies in no space; an unknown or hidden unit answers `404`.
pub(super) fn no_space_of_unit(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        // Hidden by a flag (#600) answers like unknown.
        crate::org::require_unit(call.user.id, call.id("owner_unit_id")?).await?;
        Ok(None)
    })
}

fn values_of(call: &Call) -> Map<String, Value> {
    call.input
        .get("values")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn run_fields(_call: Call) -> CommandFuture {
    Box::pin(async move { to_json(definition()?) })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "services": to_json(register(call.user.id).await?)? })) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(detail(call.user.id, call.id("service")?).await?) })
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let owner = call.id("owner_unit_id")?;
        let product_owner = call.input.get("product_owner").and_then(Value::as_u64);
        to_json(create(call.user.id, owner, &values_of(&call), product_owner).await?)
    })
}

fn run_update(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(update(call.user.id, call.id("service")?, &values_of(&call)).await?) })
}

fn run_ready(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(ready(call.user.id, call.id("service")?).await?) })
}

fn run_rework(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(rework(call.user.id, call.id("service")?).await?) })
}

fn run_health(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(health::show(call.user.id, call.id("service")?).await?) })
}

fn run_record_health(call: Call) -> CommandFuture {
    Box::pin(async move {
        let indicators = call.input.get("indicators").cloned().unwrap_or(Value::Null);
        to_json(health::record(call.user.id, call.id("service")?, &indicators).await?)
    })
}
