//! Commands whose answer is the data of one catalog service (#369): the
//! MCP door answers them only while the connection `mcp-client` is cleared
//! for that service's class of the group the answer belongs to: its data,
//! or its KPIs (CLS-01.3: metrics go by the KPI class). Every other
//! command's answer counts as intranet data (V2).
//! * A write (any method but `GET`) of such a command carries the highest
//!   class of every group of its service, stored or given, so a door
//!   cleared up to V2 neither lowers nor raises nor touches a V3 class
//!   (CLS-01, `the_mcp_door_writes_no_class_above_its_clearance`,
//!   `the_mcp_door_asks_for_no_change_of_a_service_with_a_class_above_it`).
//!
//! * A command whose path names a service (`{namespace}/{name}`) declares a
//!   [`ServiceAnswer`] next to it; a test fails for one that does not.
//! * A read runs first, so an unknown or hidden service answers `404` as on
//!   REST; a successful answer above the clearance becomes `403 held: ...`
//!   and is not returned. A write goes through every check of `execute`
//!   (the switch, the space hook's `404`) and is refused with `403` just
//!   before it runs.
//! * REST is the platform's own interface, not a connection, and is not
//!   held.

use serde_json::{Map, Value};
use ulb_core::InformationClass;

use super::{Connection, MCP_KIND, held};
use ulb_bundle_software_catalog::meta::Governs;

use crate::bundles::software_catalog::data_class::{class_of_group, highest_class};
use crate::models::User;
use crate::registry::{BeforeRunFuture, Call, Command, Method, execute, execute_checked};

/// A command whose answer is the data of one catalog service, declared
/// with `inventory::submit!` next to the command.
#[derive(Debug)]
pub struct ServiceAnswer {
    /// The command's name.
    pub command: &'static str,
    /// The entity reference of the service the input names, such as
    /// `system:default/opac`; `None` when the input names none.
    pub service: fn(&Map<String, Value>) -> Option<String>,
    /// Which class of the service the answer carries: `Governs::Data`, or
    /// `Governs::Kpi` for metrics (CLS-01.3).
    pub group: Governs,
}

inventory::collect!(ServiceAnswer);

/// Every [`ServiceAnswer`] declaration.
#[must_use]
pub fn service_answers() -> Vec<&'static ServiceAnswer> {
    inventory::iter::<ServiceAnswer>.into_iter().collect()
}

fn text(input: &Map<String, Value>, name: &str) -> Option<String> {
    match input.get(name)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
    .filter(|text| !text.trim().is_empty())
}

/// The service of a catalog path `{kind}/{namespace}/{name}`.
#[must_use]
pub fn entity_in(input: &Map<String, Value>) -> Option<String> {
    let kind = text(input, "kind")?.to_lowercase();
    Some(format!(
        "{kind}:{}/{}",
        text(input, "namespace")?.to_lowercase(),
        text(input, "name")?.to_lowercase()
    ))
}

/// The service of a path `{namespace}/{name}` that names a `System`.
#[must_use]
pub fn system_in(input: &Map<String, Value>) -> Option<String> {
    Some(format!(
        "system:{}/{}",
        text(input, "namespace")?.to_lowercase(),
        text(input, "name")?.to_lowercase()
    ))
}

/// The reason the MCP door may not carry `command`'s data for `input`, or
/// `None`.
/// The service whose data `command` answers for `input`, by the command's
/// own [`ServiceAnswer`]; `None` for a command that declares none.
#[must_use]
pub fn service_of(command: &str, input: &Map<String, Value>) -> Option<String> {
    answer_of(command, input).map(|(service, _)| service)
}

/// The service and the class group `command` answers for `input`.
fn answer_of(command: &str, input: &Map<String, Value>) -> Option<(String, Governs)> {
    service_answers()
        .into_iter()
        .find(|answer| answer.command == command)
        .and_then(|answer| (answer.service)(input).map(|service| (service, answer.group)))
}

async fn held_by_door(command: &Command, input: &Map<String, Value>) -> Option<String> {
    let class = match answer_of(command.name, input) {
        // A write may change any class of the service (CLS-01: a V2 door
        // must not lower a V3 KPI class and then read the metrics), so it
        // carries the highest class stored or given. A class that cannot be
        // read is held (V4 passes nowhere).
        Some((reference, _)) if command.method != Method::Get => {
            highest_class(&reference, input.get("values").and_then(Value::as_object))
                .await
                .unwrap_or(InformationClass::V4)
        }
        Some((reference, group)) => class_of_group(&reference, group).await.unwrap_or(InformationClass::V4),
        None => InformationClass::V2,
    };
    held(Connection::External {
        kind: MCP_KIND,
        carries: class,
    })
    .await
}

/// Runs `command` for the MCP door: as [`execute`], but the answer or the
/// write is refused with `403 held: ...` while the door is not cleared for
/// its class.
///
/// # Errors
///
/// What [`execute`] answers, or `403` when the door is held.
pub async fn execute_over_mcp(
    command: &'static Command,
    user: User,
    input: Map<String, Value>,
) -> laravel::Result<Value> {
    if command.method != Method::Get {
        // A write: refused after every other check (switch, space, `404`
        // of an unknown service) and before it runs.
        return execute_checked(command, user, input, Some(refuse_write)).await;
    }
    let value = execute(command, user, input.clone()).await?;
    match held_by_door(command, &input).await {
        None => Ok(value),
        Some(reason) => Err(laravel::abort_with(403, reason)),
    }
}

fn refuse_write<'a>(command: &'a Command, call: &'a Call) -> BeforeRunFuture<'a> {
    Box::pin(async move {
        match held_by_door(command, &call.input).await {
            None => Ok(()),
            Some(reason) => Err(laravel::abort_with(403, reason)),
        }
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn input(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    /// A name given as a number names the same service as its text: else a
    /// numeric name would leave the answer without its service's class.
    #[test]
    fn a_number_names_the_service_like_its_text() {
        let numeric = input(json!({ "kind": "System", "namespace": "default", "name": 1234 }));
        let text = input(json!({ "kind": "system", "namespace": "default", "name": "1234" }));
        assert_eq!(entity_in(&numeric).as_deref(), Some("system:default/1234"));
        assert_eq!(entity_in(&numeric), entity_in(&text));
        assert_eq!(system_in(&numeric).as_deref(), Some("system:default/1234"));
    }

    /// Each command reads the service by its own declaration, and a command
    /// without one names none, whatever its input holds.
    #[test]
    fn a_command_names_its_service_by_its_own_declaration() {
        let system = input(json!({ "namespace": "default", "name": "opac" }));
        let entity = input(json!({ "kind": "component", "namespace": "default", "name": "opac" }));
        assert_eq!(
            service_of("metrics_reports.show", &system).as_deref(),
            Some("system:default/opac")
        );
        assert_eq!(
            service_of("software_catalog.show", &entity).as_deref(),
            Some("component:default/opac")
        );
        assert_eq!(service_of("software_catalog.show", &system), None, "needs its kind");
        for answer in service_answers() {
            assert!(
                service_of(answer.command, &entity).is_some(),
                "{} names the service of a full entity path",
                answer.command
            );
        }
        assert_eq!(service_of("software_catalog.index", &entity), None);
        assert_eq!(service_of("no.such.command", &entity), None);
    }

    #[test]
    fn blank_missing_or_other_values_name_no_service() {
        for value in [
            json!({ "namespace": "default", "name": "opac" }),
            json!({ "kind": "system", "namespace": " ", "name": "opac" }),
            json!({ "kind": "system", "namespace": "default", "name": true }),
            json!({ "kind": "system", "namespace": "default", "name": ["opac"] }),
        ] {
            assert_eq!(entity_in(&input(value.clone())), None, "{value}");
        }
    }
}
