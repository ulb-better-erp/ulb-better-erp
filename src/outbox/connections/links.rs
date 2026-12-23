//! Links of catalog services to connection kinds (#369, DAC-01,
//! `okf/architecture/data-access.md` section 3).
//!
//! A service sends data over a connection only while it is linked to its
//! kind and its data class fits the class the kind is cleared for
//! (`ulb_core::zone::data_access::may_transfer`). [`held_for`] decides that
//! at every transfer from the current classes, never from the stored
//! state. The stored state (`suspended_since`, `reason`) is for the
//! people: [`refresh_service`] and [`refresh_kind`] keep it in step when a
//! class or a clearance changes, and never delete a link, so it resumes
//! when the classes fit again.

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_software_catalog::meta::Governs;
use ulb_core::events::{Actor, NewEvent, PLATFORM};
use ulb_core::reference::RefId;
use ulb_core::registry::CORE;
use ulb_core::zone::data_access::{self as rules, LinkState};
use ulb_core::{Classified, InformationClass};

use super::answers::{ServiceList, array_at, nothing_to_correct};
use super::{Connection, cleared, held, kinds, require_clear};
use crate::bundles::software_catalog::data_class::{DataClassChanged, DataClassListener, ListenerFuture, data_class};
use crate::bundles::software_catalog::{self, CatalogEntity};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::registry::status::AnswerStatus;
use crate::registry::{Call, Command, CommandFuture, Method, ShowsNoPersons};
use crate::zones::ZONE;

/// The link of one service to one connection kind.
#[model(table = "data_connection_links")]
pub struct DataConnectionLink {
    pub id: u64,
    pub kind: String,
    pub service: String,
    pub suspended_since: Option<Timestamp>,
    pub reason: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Which service sends over which connection is configuration of the
/// intranet platform [D]; no person is stored.
impl Classified for DataConnectionLink {
    const CLASS: InformationClass = InformationClass::V2;
}

async fn link_of(kind: &str, service: &str) -> laravel::Result<Option<DataConnectionLink>> {
    db::query!("SELECT * FROM data_connection_links WHERE kind = {kind} AND service = {service}")
        .select_one_as::<DataConnectionLink>()
        .await
}

/// Why data of `service` (an entity reference such as
/// `system:default/opac`) may not move over `connection` now, or `None`
/// when it may. Computed at every transfer from the current classes: the
/// connection's own reason first, then a missing link, then the service's
/// data class against the clearance. An error holds it too.
pub async fn held_for(connection: Connection, service: &str) -> Option<String> {
    if let Some(reason) = held(connection).await {
        return Some(reason);
    }
    let Connection::External { kind, .. } = connection else {
        return None;
    };
    match decide(kind, service).await {
        Ok(None) => None,
        Ok(Some(reason)) => Some(format!("held: {reason}")),
        Err(error) => Some(format!("held: link of `{service}` to `{kind}` unknown: {error}")),
    }
}

/// The reason `service` may not send over `kind`, from the current state.
async fn decide(kind: &str, service: &str) -> laravel::Result<Option<String>> {
    if link_of(kind, service).await?.is_none() {
        return Ok(Some(format!("`{service}` is not linked to `{kind}`")));
    }
    let (class, cleared) = (data_class(service).await?, cleared(kind).await?);
    Ok(reason_above(kind, class, cleared))
}

/// Why data of class `data` may not move over `kind` cleared for
/// `cleared`, or `None` when it may.
fn reason_above(kind: &str, data: InformationClass, cleared: InformationClass) -> Option<String> {
    match rules::link_state(ZONE, data, cleared) {
        LinkState::Linked => None,
        LinkState::Suspended => Some(format!(
            "data class {data} is above the clearance {cleared} of `{kind}`"
        )),
    }
}

/// Sets the stored state of `link` from `reason`: suspended with it, or
/// linked without. Writes only a change; logs it.
async fn settle(link: &DataConnectionLink, reason: Option<String>) -> laravel::Result<()> {
    let suspended = link.suspended_since.is_some();
    if suspended == reason.is_some() && link.reason == reason {
        return Ok(());
    }
    let now = laravel::now().timestamp();
    let since = reason.as_ref().map(|_| link.suspended_since.unwrap_or(now));
    // One transaction (a savepoint inside another): the link's state and its
    // event commit or fail together, so the history never lacks a change.
    db::transaction(async |_| {
        let id = link.id.cast_signed();
        db::query!(
            "UPDATE data_connection_links SET suspended_since = {since}, reason = {reason}, updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        // A changed reason of a suspended link is logged like a new suspension.
        match &reason {
            Some(reason) => {
                tracing::warn!(kind = %link.kind, service = %link.service, %reason, "connection link suspended");
            }
            None => tracing::info!(kind = %link.kind, service = %link.service, "connection link resumed"),
        }
        Box::pin(record(link, reason.as_deref())).await
    })
    .await
}

/// Appends the change to the history of the service's catalog entity
/// (`CE-<id>`): a suspension (also for a new reason) or a resumption.
/// A service without a catalog entity has no history: only a warning.
async fn record(link: &DataConnectionLink, reason: Option<&str>) -> laravel::Result<()> {
    let service = link.service.as_str();
    let Some(entity) = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(service)).await? else {
        tracing::warn!(kind = %link.kind, %service, "connection link change has no catalog entity to record on");
        return Ok(());
    };
    let (action, before, after) = match reason {
        Some(reason) => (
            "connection.suspended",
            None,
            json!({ "kind": link.kind, "reason": reason }),
        ),
        None => (
            "connection.resumed",
            Some(json!({ "kind": link.kind, "reason": link.reason })),
            json!({ "kind": link.kind }),
        ),
    };
    let artifact =
        RefId::new(software_catalog::PREFIX, entity.id).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    // A refused event is an error, never swallowed: the history must not
    // silently lack a change.
    crate::events::log::append(NewEvent {
        artifact,
        actor: Actor::System,
        action: action.to_owned(),
        source: PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        before,
        after: Some(after),
        scope: None,
    })
    .await?
    .map_err(|error| laravel::abort_with(500, error.to_string()))?;
    Ok(())
}

/// Links `service` to `kind` for the first time, as a read of the service
/// from that system does (#834). Like `data_access.links.store`, a link is
/// made only while the service's data class may move over `kind`
/// (`may_transfer`): a service above the clearance stays unlinked, so
/// lowering its class later never opens a link nobody made. An existing
/// row is never overwritten.
///
/// # Errors
///
/// Database errors.
pub async fn link_new(kind: &str, service: &str) -> laravel::Result<()> {
    if !rules::may_transfer(ZONE, data_class(service).await?, cleared(kind).await?) {
        return Ok(());
    }
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connection_links (kind, service, created_at, updated_at)
         VALUES ({kind}, {service}, {now}, {now}) ON CONFLICT (kind, service) DO NOTHING"
    )
    .update()
    .await?;
    Ok(())
}

/// Recomputes the state of every link of `reference`, whose data class is
/// now `class`.
///
/// # Errors
///
/// Database errors.
pub async fn refresh_service(reference: &str, class: InformationClass) -> laravel::Result<()> {
    let rows = db::query!("SELECT * FROM data_connection_links WHERE service = {reference} ORDER BY id")
        .select_as::<DataConnectionLink>()
        .await?;
    for link in rows {
        let cleared = cleared(&link.kind).await?;
        Box::pin(settle(&link, reason_above(&link.kind, class, cleared))).await?;
    }
    Ok(())
}

/// Recomputes the state of every link of `kind`, whose clearance changed.
///
/// # Errors
///
/// Database errors.
pub async fn refresh_kind(kind: &str) -> laravel::Result<()> {
    let cleared = cleared(kind).await?;
    let rows = db::query!("SELECT * FROM data_connection_links WHERE kind = {kind} ORDER BY id")
        .select_as::<DataConnectionLink>()
        .await?;
    for link in rows {
        let class = data_class(&link.service).await?;
        Box::pin(settle(&link, reason_above(kind, class, cleared))).await?;
    }
    Ok(())
}

fn suspend_on_change(changed: DataClassChanged) -> ListenerFuture {
    Box::pin(async move { refresh_service(&changed.reference, changed.after).await })
}

inventory::submit! {
    DataClassListener { key: "data_access.connections.suspend", on_change: suspend_on_change }
}

/// The links of `reference` as the service page shows them.
///
/// # Errors
///
/// Database errors.
pub async fn of_service(reference: &str) -> laravel::Result<Vec<Value>> {
    let rows = db::query!("SELECT * FROM data_connection_links WHERE service = {reference} ORDER BY kind")
        .select_as::<DataConnectionLink>()
        .await?;
    Ok(rows
        .into_iter()
        .map(|link| {
            json!({
                "kind": link.kind,
                "state": state_of(&link),
                "reason": link.reason,
            })
        })
        .collect())
}

/// How many links of each service are suspended, by reference.
///
/// # Errors
///
/// Database errors.
pub async fn suspended_counts() -> laravel::Result<std::collections::BTreeMap<String, usize>> {
    let rows = db::query!("SELECT * FROM data_connection_links WHERE suspended_since IS NOT NULL")
        .select_as::<DataConnectionLink>()
        .await?;
    let mut counts = std::collections::BTreeMap::new();
    for link in rows {
        *counts.entry(link.service).or_insert(0) += 1;
    }
    Ok(counts)
}

fn state_of(link: &DataConnectionLink) -> &'static str {
    if link.suspended_since.is_some() {
        "suspended"
    } else {
        "linked"
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Filter {
    kind: Option<String>,
    service: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    kind: String,
    service: String,
}

fn index_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": { "type": "string", "description": "Only this connection kind" },
            "service": { "type": "string", "description": "Only this service, as an entity reference" },
        },
        "additionalProperties": false,
    })
}

fn target_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": { "type": "string", "description": "Connection kind, e.g. `grafana`" },
            "service": { "type": "string", "description": "Catalog entity reference, e.g. `system:default/opac`" },
        },
        "required": ["kind", "service"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.links.index",
        method: Method::Get,
        path: "/api/data-connection-links",
        status: 200,
        description: "Lists the links of catalog services to connection kinds with their state (linked, or \
            suspended with the reason), the service's data class and the class the kind is cleared for; filter by \
            kind or service. Needs data_access.connections.clear at the root, else 403.",
        input_schema: index_schema,
        run: index,
    }
}

inventory::submit! {
    ServiceList {
        command: "data_access.links.index",
        group: Governs::Data,
        entries: |answer| array_at(answer, "links"),
        services: |link| link.get("service").and_then(Value::as_str).map(|service| vec![service.to_owned()]),
        after: nothing_to_correct,
    }
}

inventory::submit! {
    ShowsNoPersons {
        command: "data_access.links.index",
        reason: "services, connection kinds and classes; no person is stored with a link",
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.links.store",
        method: Method::Post,
        path: "/api/data-connections/{kind}/links",
        status: 201,
        description: "Links a catalog service to a connection kind, so its data may move over it. Answers 201, or \
            200 when the link was there already. 422 when the service's data class is above the class the kind is \
            cleared for (or is V3 in zone N), 404 for an unknown kind or service, 403 without \
            data_access.connections.clear at the root.",
        input_schema: target_schema,
        run: store,
    }
}

inventory::submit! {
    AnswerStatus { command: "data_access.links.store", of: |value| if value["created"] == true { 201 } else { 200 } }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.links.destroy",
        method: Method::Delete,
        path: "/api/data-connections/{kind}/links",
        status: 200,
        description: "Removes the link of a service to a connection kind. 404 when there is none, 403 without \
            data_access.connections.clear at the root.",
        input_schema: target_schema,
        run: destroy,
    }
}

/// Every link as `data_access.links.index` lists it.
///
/// # Errors
///
/// Database errors.
pub async fn all() -> laravel::Result<Vec<Value>> {
    let rows = db::query!("SELECT * FROM data_connection_links ORDER BY kind, service")
        .select_as::<DataConnectionLink>()
        .await?;
    let mut links = Vec::with_capacity(rows.len());
    for link in rows {
        links.push(json!({
            "kind": link.kind,
            "service": link.service,
            "state": state_of(&link),
            "suspended_since": link.suspended_since.map(|at| at.as_second()),
            "reason": link.reason,
            "data_class": data_class(&link.service).await?.label(),
            "cleared_up_to": cleared(&link.kind).await?.label(),
        }));
    }
    Ok(links)
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let filter: Filter = if call.input.is_empty() {
            Filter::default()
        } else {
            call.input()?
        };
        require_clear(&call.user).await?;
        let links: Vec<Value> = all()
            .await?
            .into_iter()
            .filter(|link| {
                filter.kind.as_ref().is_none_or(|kind| link["kind"] == *kind)
                    && filter
                        .service
                        .as_ref()
                        .is_none_or(|service| link["service"] == *service)
            })
            .collect();
        Ok(json!({ "links": links }))
    })
}

/// The kind and the canonical reference of an existing catalog entity.
async fn resolve(target: &Target) -> laravel::Result<(&'static str, String)> {
    let Some(kind) = kinds().into_iter().find(|kind| *kind == target.kind) else {
        return Err(laravel::abort_with(
            404,
            format!("unknown connection kind `{}`", target.kind),
        ));
    };
    let unknown = || laravel::abort_with(404, format!("unknown service `{}`", target.service));
    let (entity_kind, rest) = target.service.split_once(':').ok_or_else(unknown)?;
    let (namespace, name) = rest.split_once('/').ok_or_else(unknown)?;
    let (entity, _) = crate::bundles::software_catalog::find(entity_kind, namespace, name)
        .await
        .map_err(|_| unknown())?;
    Ok((kind, entity.reference.to_string()))
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let target: Target = call.input()?;
        require_clear(&call.user).await?;
        let (kind, service) = resolve(&target).await?;
        let created = if link_of(kind, &service).await?.is_some() {
            false
        } else {
            let (class, cleared) = (data_class(&service).await?, cleared(kind).await?);
            if !rules::may_transfer(ZONE, class, cleared) {
                return Err(laravel::abort_with(
                    422,
                    format!(
                        "`{service}` carries data class {class}, but `{kind}` is cleared up to {cleared} in zone {ZONE}"
                    ),
                ));
            }
            let now = laravel::now().timestamp();
            db::query!(
                "INSERT INTO data_connection_links (kind, service, created_at, updated_at)
                 VALUES ({kind}, {service}, {now}, {now}) ON CONFLICT (kind, service) DO NOTHING"
            )
            .update()
            .await?;
            true
        };
        let link = link_of(kind, &service).await?.ok_or_else(|| laravel::abort(500))?;
        Ok(json!({
            "kind": link.kind,
            "service": link.service,
            "state": state_of(&link),
            "created": created,
        }))
    })
}

fn destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let target: Target = call.input()?;
        require_clear(&call.user).await?;
        let (kind, service) = (target.kind.as_str(), target.service.as_str());
        let removed = db::query!("DELETE FROM data_connection_links WHERE kind = {kind} AND service = {service}")
            .update()
            .await?;
        laravel::abort_unless(removed > 0, 404)?;
        Ok(json!({ "kind": kind, "service": service, "removed": true }))
    })
}

inventory::submit! {
    DemoSet {
        key: "core-connection-links",
        depends_on: &["software-catalog"],
        description: "The OPAC linked to GitLab (cleared for V2: sends) and to Grafana (cleared for V1 only: its \
            link is suspended and shows as a problem)",
        seed: seed_demo,
    }
}

/// Links the OPAC to `gitlab` and `grafana`; each link's state is then
/// computed from the classes, as after any change. An existing link stays.
fn seed_demo(_context: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async move {
        let service = "component:default/opac";
        let now = laravel::now().timestamp();
        for kind in ["gitlab", "grafana"] {
            db::query!(
                "INSERT INTO data_connection_links (kind, service, created_at, updated_at)
                 VALUES ({kind}, {service}, {now}, {now}) ON CONFLICT (kind, service) DO NOTHING"
            )
            .update()
            .await?;
        }
        refresh_service(service, data_class(service).await?).await
    })
}
