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
//! * A list names many services (#835): a command that lists them declares
//!   a [`ServiceList`], and over MCP every entry that names a service above
//!   the clearance is left out; the list then corrects what else would name
//!   one (a total, a facet, a source). A single answer that names other
//!   services (a relation) declares a [`ServiceCorrection`].
//! * REST is the platform's own interface, not a connection, and is not
//!   held.

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;

use serde_json::{Map, Value};
use ulb_core::InformationClass;

use super::{Connection, MCP_KIND, held};
use ulb_bundle_software_catalog::meta::Governs;

use crate::bundles::software_catalog::CatalogEntity;
use crate::bundles::software_catalog::data_class::{class_of_group, highest_class};
use crate::bundles::software_catalog::meta;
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

/// What a correction answers: the answer, corrected.
pub type CorrectedFuture = Pin<Box<dyn Future<Output = laravel::Result<Value>> + Send>>;

/// The call a correction belongs to: who asked, with which input.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    /// The caller's account; a correction that recomputes the answer
    /// computes it for this viewer.
    pub user_id: u64,
    /// The command's input.
    pub input: Map<String, Value>,
}

/// Corrects `answer` of the call `asked` so that it names none of the
/// `held` services (the catalog services the door may not carry). Async
/// because a correction may recompute from the source instead of patching
/// the JSON (the catalog list does).
pub type Correct = fn(answer: Value, asked: Asked, held: BTreeSet<String>) -> CorrectedFuture;

/// A command whose answer is a list of services, declared with
/// `inventory::submit!` next to the command (#835). Over MCP the entries
/// that name a service above the door's clearance are left out; the list
/// itself stays an answer at the door's own class.
#[derive(Debug)]
pub struct ServiceList {
    /// The command's name.
    pub command: &'static str,
    /// The array of entries in the answer.
    pub entries: fn(&mut Value) -> Option<&mut Vec<Value>>,
    /// Which class of a listed service counts: `Governs::Data`, or
    /// `Governs::Kpi` for a list of metrics (CLS-01.3).
    pub group: Governs,
    /// Every service one entry names (the entry is left out when the door
    /// may not carry any of them); `None` when the entry's service cannot
    /// be read, so the entry is left out too (fail closed), and `Some` of
    /// none for an entry that names none.
    pub services: fn(&Value) -> Option<Vec<String>>,
    /// Corrects the rest of the answer, which may count or name the held
    /// services too (a total, a facet, a source).
    pub after: Correct,
}

inventory::collect!(ServiceList);

/// Every [`ServiceList`] declaration.
#[must_use]
pub fn service_lists() -> Vec<&'static ServiceList> {
    inventory::iter::<ServiceList>.into_iter().collect()
}

/// A command whose answer is one service's data and may name other
/// services (a relation, the system it is part of), declared next to its
/// [`ServiceAnswer`] (#835). The answer is corrected, or refused, after the
/// door has cleared the service itself.
#[derive(Debug)]
pub struct ServiceCorrection {
    /// The command's name.
    pub command: &'static str,
    /// The correction.
    pub after: Correct,
}

inventory::collect!(ServiceCorrection);

/// The array `key` of an answer object.
pub fn array_at<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Vec<Value>> {
    value.get_mut(key)?.as_array_mut()
}

/// A [`Correct`] for an answer that names nothing else.
pub fn nothing_to_correct(answer: Value, _asked: Asked, _held: BTreeSet<String>) -> CorrectedFuture {
    Box::pin(async move { Ok(answer) })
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

tokio::task_local! {
    /// The connection kind of the model behind the MCP client of the
    /// current call (`mcp-<model>`, CLS-03.5).
    static MODEL_KIND: String;
}

/// Runs `work` for a client whose model is connection kind `kind`: the
/// door carries a class only when that kind is cleared for it too.
pub async fn for_model_kind<F: Future>(kind: String, work: F) -> F::Output {
    MODEL_KIND.scope(kind, work).await
}

/// Whether the current call comes from a registered MCP client.
#[must_use]
pub fn from_client() -> bool {
    MODEL_KIND.try_with(|_| ()).is_ok()
}

/// The reason the door, or the model of the client behind it, may not
/// carry `class`, or `None`.
async fn held_at(class: InformationClass) -> Option<String> {
    if let Some(reason) = held(Connection::External {
        kind: MCP_KIND,
        carries: class,
    })
    .await
    {
        return Some(reason);
    }
    let kind = MODEL_KIND.try_with(Clone::clone).ok()?;
    match super::cleared(&kind).await {
        Ok(cleared) if ulb_core::zone::data_access::may_transfer(crate::zones::ZONE, class, cleared) => None,
        Ok(cleared) => Some(format!(
            "{}: the model `{kind}` is cleared up to {cleared}, the data is {class}",
            super::ai_calls::NOT_CLEARED
        )),
        Err(error) => Some(format!("held: clearance of `{kind}` unknown: {error}")),
    }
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
    held_at(class).await
}

/// The catalog services the door may not carry now, read once for one
/// call: each stored service whose data class is above the clearance
/// (`held` is asked once for each class, not once for each service). A
/// service without values is V2 as [`data_class`] counts it, so it is held
/// when the clearance is below V2; a reference the catalog does not hold
/// names no service and counts as V2 the same way. The set covers every
/// stored service, also one this zone does not admit to the lists (REST
/// does not list it, but a link or a dataset may still name it); a list
/// that counts takes the admitted ones out of its own set.
///
/// # Errors
///
/// A database error.
pub async fn held_services(group: Governs) -> laravel::Result<BTreeSet<String>> {
    let values = meta::all_values().await?;
    let mut references: BTreeSet<String> = values.keys().cloned().collect();
    references.extend(
        CatalogEntity::query()
            .pluck::<_, String>(CatalogEntity::entity_ref)
            .await?,
    );
    let none = Map::new();
    let mut verdicts: HashMap<InformationClass, bool> = HashMap::new();
    let mut held_set = BTreeSet::new();
    for reference in references {
        let class = meta::class_for(values.get(&reference).unwrap_or(&none), group);
        let held = match verdicts.get(&class) {
            Some(held) => *held,
            None => {
                let held = held_at(class).await.is_some();
                verdicts.insert(class, held);
                held
            }
        };
        if held {
            held_set.insert(reference);
        }
    }
    Ok(held_set)
}

/// `value` without the entries of `list` that name a held service.
fn leave_out_held(list: &ServiceList, value: &mut Value, held: &BTreeSet<String>) {
    if let Some(entries) = (list.entries)(value) {
        entries.retain(|entry| {
            (list.services)(entry).is_some_and(|named| !named.iter().any(|service| held.contains(service)))
        });
    }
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
        // of an unknown service) and before it runs; its answer may name
        // services too (an edit answers the page), so it is corrected. It
        // runs behind the door's ceiling (CLS-02.11).
        let asked = Asked {
            user_id: user.id,
            input: input.clone(),
        };
        let ceiling = door_ceiling().await;
        let value =
            crate::references::classes::behind_door(ceiling, execute_checked(command, user, input, Some(refuse_write)))
                .await?;
        return corrected(command, value, asked).await;
    }
    let asked = Asked {
        user_id: user.id,
        input: input.clone(),
    };
    let ceiling = door_ceiling().await;
    let value = crate::references::classes::behind_door(ceiling, execute(command, user, input)).await?;
    if let Some(reason) = held_by_door(command, &asked.input).await {
        return Err(laravel::abort_with(403, reason));
    }
    corrected(command, value, asked).await
}

/// The [`ServiceCorrection`] that `command` declares, if any.
fn correction_of(command: &str) -> Option<&'static ServiceCorrection> {
    inventory::iter::<ServiceCorrection>
        .into_iter()
        .find(|correction| correction.command == command)
}

/// `value`, the answer of `command`, without what names a held service, by
/// the command's [`ServiceList`] and [`ServiceCorrection`].
async fn corrected(command: &Command, mut value: Value, asked: Asked) -> laravel::Result<Value> {
    let list = service_lists().into_iter().find(|list| list.command == command.name);
    let correction = correction_of(command.name);
    if list.is_none() && correction.is_none() {
        return Ok(value);
    }
    // One snapshot for the whole call, so the entries and the corrections
    // agree on what is held.
    let held = held_services(Governs::Data).await?;
    if let Some(list) = list {
        // A list of metrics goes by the KPI class (CLS-01.3).
        let held = match list.group {
            Governs::Data => held.clone(),
            group => held_services(group).await?,
        };
        leave_out_held(list, &mut value, &held);
        value = (list.after)(value, asked.clone(), held).await?;
    }
    if let Some(correction) = correction {
        value = (correction.after)(value, asked, held).await?;
    }
    Ok(value)
}

/// The highest class the MCP door is cleared for now; V1 passes always
/// (open data), so it is the floor.
pub async fn door_ceiling() -> InformationClass {
    for class in [InformationClass::V3, InformationClass::V2] {
        if held(Connection::External {
            kind: MCP_KIND,
            carries: class,
        })
        .await
        .is_none()
        {
            return class;
        }
    }
    InformationClass::V1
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

    /// An entry names its services by the declaration; the entries are the
    /// array of the answer, and an answer without one has none. An entry
    /// whose service cannot be read names `None`.
    #[test]
    fn a_list_reads_its_entries_and_their_services() {
        let mut answer = json!({ "services": [{ "namespace": "Default", "name": "Opac" }], "other": 1 });
        assert_eq!(array_at(&mut answer, "services").map(|entries| entries.len()), Some(1));
        assert!(array_at(&mut answer, "other").is_none());
        assert!(array_at(&mut answer, "missing").is_none());
        let lists = service_lists();
        let list = |name: &str| *lists.iter().find(|list| list.command == name).expect("declared");
        let entry = answer["services"][0].clone();
        assert_eq!(
            (list("metrics_reports.index").services)(&entry),
            Some(vec!["system:default/opac".to_owned()])
        );
        assert_eq!((list("metrics_reports.index").services)(&json!("text")), None);
        assert_eq!(
            (list("software_catalog.index").services)(&json!({ "ref": "system:default/a" })),
            Some(vec!["system:default/a".to_owned()])
        );
        assert_eq!((list("software_catalog.index").services)(&json!({ "ref": 1 })), None);
        assert_eq!((list("software_catalog.index").services)(&json!({})), None);
        assert_eq!(
            (list("data_access.links.index").services)(&json!({ "service": "system:default/a" })),
            Some(vec!["system:default/a".to_owned()])
        );
        assert_eq!(
            (list("data_access.links.index").services)(&json!({ "service": 1 })),
            None
        );
        assert_eq!((list("data_access.links.index").services)(&json!({})), None);
    }

    fn sources_of(entry: &Value) -> Option<Vec<String>> {
        let sources = entry.get("sources")?.as_array()?;
        Some(sources.iter().filter_map(Value::as_str).map(str::to_owned).collect())
    }

    /// An entry that names a held service goes, whichever of several it is;
    /// an entry whose services cannot be read goes too (fail closed); the
    /// others stay, also those that name none.
    #[test]
    fn an_entry_naming_any_held_service_or_none_readable_is_left_out() {
        let held = BTreeSet::from(["system:default/geheim".to_owned()]);
        let list = ServiceList {
            group: Governs::Data,
            command: "test.index",
            entries: |answer| array_at(answer, "datasets"),
            services: |entry| {
                if entry.get("unreadable").is_some() {
                    None
                } else {
                    Some(sources_of(entry).unwrap_or_default())
                }
            },
            after: nothing_to_correct,
        };
        let mut answer = json!({ "datasets": [
            { "key": "open", "sources": ["system:default/offen"] },
            { "key": "mixed", "sources": ["system:default/offen", "system:default/geheim"] },
            { "key": "unread", "unreadable": true },
            { "key": "none" },
        ] });
        leave_out_held(&list, &mut answer, &held);
        assert_eq!(
            answer,
            json!({ "datasets": [{ "key": "open", "sources": ["system:default/offen"] }, { "key": "none" }] })
        );
        let mut other = json!({ "other": [1] });
        leave_out_held(&list, &mut other, &held);
        assert_eq!(other, json!({ "other": [1] }));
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

    /// A command finds its own correction and only that one; a command that
    /// declares none gets none, so its answer goes out as it is.
    #[test]
    fn a_command_finds_only_its_own_correction() {
        for name in ["software_catalog.show", "software_catalog.meta.update"] {
            assert_eq!(correction_of(name).map(|correction| correction.command), Some(name));
        }
        assert!(correction_of("software_catalog.index").is_none());
        assert!(correction_of("no.such.command").is_none());
    }
}
