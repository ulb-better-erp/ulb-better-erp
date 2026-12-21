//! The commands of the bundle `metrics-reports`: one implementation each
//! for REST and MCP (`okf/architecture/registry.md`).

use serde_json::{Map, Value, json};
use ulb_bundle_software_catalog::meta::Governs;

use super::{KEY, listing, metrics, now_ms, services};
use crate::outbox::connections::answers::{ServiceAnswer, ServiceList, array_at, nothing_to_correct, system_in};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn text_property(description: &str) -> Value {
    json!({ "type": "string", "maxLength": 255, "description": description })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "metrics_reports.index", method: Method::Get, path: "/api/service-metrics", status: 200,
        description: "Lists the services whose metrics you may see (a System of the software catalog with an owning \
            team; you need metrics_reports.view on that team and clearance for the service's KPI class).",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "metrics_reports.index", space: SpaceOf::Instance } }
inventory::submit! {
    ServiceList {
        command: "metrics_reports.index",
        group: Governs::Kpi,
        entries: |answer| array_at(answer, "services"),
        services: |entry| entry.as_object().and_then(system_in).map(|service| vec![service]),
        after: nothing_to_correct,
    }
}
inventory::submit! {
    ShowsNoPersons { command: "metrics_reports.index", reason: "services and their owning teams, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "metrics_reports.show", method: Method::Get, path: "/api/service-metrics/{namespace}/{name}",
        status: 200,
        description: "Shows the DORA metrics of one service over the last 90 days, from GitLab: deployment frequency \
            (count, cadence such as per_week 2, weekly counts), lead time for changes (median from merge to \
            production), change failure rate (incidents per deployment) and time to restore (median time an \
            incident was open); each with the count it rests on, null without data. Also the GitLab projects read \
            and when. 404 if the service does not exist or you may not see its metrics.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "namespace": text_property("Namespace of the catalog System, usually default"),
                "name": text_property("Name of the catalog System"),
            },
            "required": ["namespace", "name"],
            "additionalProperties": false,
        }),
        run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "metrics_reports.show", space: SpaceOf::Object(no_space_of_service) } }
inventory::submit! {
    ServiceAnswer { command: "metrics_reports.show", service: system_in, group: Governs::Kpi }
}
inventory::submit! {
    ShowsNoPersons {
        command: "metrics_reports.show",
        reason: "counts and durations of deployments and incidents, never who deployed or reported",
    }
}

/// The text in `name` (a path value of digits arrives as a number).
pub(super) fn text_of(input: &Map<String, Value>, name: &str) -> Option<String> {
    match input.get(name)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
    .filter(|text| !text.trim().is_empty())
}

/// Services lie in no space; a name that is no service answers `404`
/// before the switch check. Whether the caller may see it is decided by
/// the command, with the same `404`.
fn no_space_of_service(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        let (namespace, name) = (part("namespace")?, part("name")?);
        let known = services()
            .await?
            .iter()
            .any(|service| service.namespace == namespace && service.name == name);
        laravel::abort_unless(known, 404)?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(json!({ "services": listing(call.user.id).await? })) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        to_json(metrics(call.user.id, &part("namespace")?, &part("name")?, now_ms()).await?)
    })
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
