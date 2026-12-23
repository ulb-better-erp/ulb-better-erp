//! The history of a catalog entity's connection links (#833, part of #369;
//! `okf/architecture/data-access.md` section 3: "an event in the
//! history"). Catalog entities are an artifact type of the event log
//! (`CE-<catalog_entities.id>`, class V2). Suspending a link of a service
//! to a connection kind appends `connection.suspended` (after: kind and
//! reason), resuming it `connection.resumed` (before: kind and reason,
//! after: kind); the actor is the system, the source the platform. A new
//! reason of a suspended link is a new suspension; a refresh that changes
//! nothing appends nothing. The history is read through `events.history`
//! with `CE-<id>`, only by whoever may read the entity in the catalog; the
//! entity page names its `CE-<id>`.
//!
//! The catalog of these tests: the systems `opac` and `portal`, owned by
//! the team `Team`, whose lead edits their extra information through the
//! real path (`software_catalog.meta.update`, so the `DataClassListener`s
//! run), as in `tests/data_connection_links.rs`.

mod doors;

use app::bundles::software_catalog::{CatalogEntity, meta, store_source};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::connections::{self, links};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::InformationClass;
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

const OPAC: &str = "system:default/opac";
const PORTAL: &str = "system:default/portal";
const SUSPENDED: &str = "connection.suspended";
const RESUMED: &str = "connection.resumed";

const CATALOG: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: opac
  title: OPAC
spec:
  owner: team
---
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: portal
  title: Portal
spec:
  owner: team
";

/// The root with two holders of the clearing key and a member without
/// it; the team below it whose lead manages the catalog entries.
struct Org {
    first: User,
    second: User,
    stranger: User,
    lead: User,
    /// A second lead of the team: approves a class change from or to V3
    /// (CLS-01.7).
    approver: User,
    team: OrgUnit,
}

async fn member(unit: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

async fn org() -> Org {
    let kind = create!(OrgUnitKind {
        key: "ebene",
        label: "Ebene",
        isolated: false,
        owns_services: false
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: None,
        kind_id: kind.id,
        name: "Wurzel"
    })
    .await
    .unwrap();
    let role = create!(Role {
        org_unit_id: root.id,
        name: "Anbindungen"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: CONNECTIONS_CLEAR
    })
    .await
    .unwrap();
    let mut holders = Vec::new();
    for _ in 0..2 {
        let user = member(&root).await;
        create!(RoleAssignment {
            role_id: role.id,
            user_id: user.id,
            org_unit_id: root.id
        })
        .await
        .unwrap();
        holders.push(user);
    }
    let stranger = member(&root).await;
    let team = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind.id,
        name: "Team"
    })
    .await
    .unwrap();
    let lead = member(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let approver = member(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, approver.id, team.id)
        .await
        .unwrap();
    let second = holders.pop().unwrap();
    let first = holders.pop().unwrap();
    Org {
        first,
        second,
        stranger,
        lead,
        approver,
        team,
    }
}

/// The extra information with data class `data` and code class `code`
/// (the code class governs whether the zone admits the entry).
fn values(org: &Org, data: &str, code: &str) -> Value {
    json!({
        "confidentiality_data": data,
        "confidentiality_code": code,
        "confidentiality_docs": "V1",
        "owning_unit": org.team.id,
    })
}

/// Stores the catalog; `opac` and `portal` start with the given data
/// classes (stored directly, as a sync or the demo would: no listener).
async fn catalog(org: &Org, opac: &str, portal: &str) {
    let entities = ulb_bundle_software_catalog::read_file(CATALOG).unwrap().entities;
    store_source("demo:link-history", &entities).await.unwrap();
    for (reference, class) in [(OPAC, opac), (PORTAL, portal)] {
        let stored = values(org, class, "V1").as_object().cloned().unwrap();
        meta::store(reference, &stored).await.unwrap();
    }
}

fn at(reference: &str) -> Value {
    let (kind, rest) = reference.split_once(':').unwrap();
    let (namespace, name) = rest.split_once('/').unwrap();
    json!({ "kind": kind, "namespace": namespace, "name": name })
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// Changes the extra information of `reference` the way a person does:
/// through `software_catalog.meta.update`, so every `DataClassListener`
/// runs. A class change from or to V3 waits for a second person
/// (CLS-01.7): the team's other lead approves it.
async fn set_values(app: &Application, org: &Org, reference: &str, data: &str, code: &str) {
    let mut input = at(reference);
    input["values"] = values(org, data, code);
    let (status, body) = doors::rest(app, &org.lead, command("software_catalog.meta.update"), &input).await;
    assert_eq!(status, 200, "{reference} to {data}/{code}: {body}");
    if !body["meta"]["pending"].is_null() {
        let (status, body) = doors::rest(
            app,
            &org.approver,
            command("software_catalog.meta.approve"),
            &at(reference),
        )
        .await;
        assert_eq!(status, 200, "{reference} to {data}/{code} approved: {body}");
    }
}

/// Changes the data class of `reference` (code class V1).
async fn set_class(app: &Application, org: &Org, reference: &str, class: &str) {
    set_values(app, org, reference, class, "V1").await;
}

/// One call of `data_access.connections.clear` by `user`; returns the
/// answer's status (`cleared` or `requested`).
async fn clear_by(app: &Application, user: &User, kind: &str, class: &str) -> Value {
    let (status, body) = doors::rest(
        app,
        user,
        command("data_access.connections.clear"),
        &json!({ "kind": kind, "class": class }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    body["status"].clone()
}

/// Sets the clearance of `kind` the way the key holders do: the first asks
/// (or lowers), the second applies a raise (or keeps).
async fn clear(app: &Application, org: &Org, kind: &str, class: &str) {
    clear_by(app, &org.first, kind, class).await;
    clear_by(app, &org.second, kind, class).await;
    assert_eq!(connections::cleared(kind).await.unwrap().label(), class);
}

async fn link(app: &Application, org: &Org, kind: &str, service: &str) {
    let (status, body) = doors::rest(
        app,
        &org.first,
        command("data_access.links.store"),
        &json!({ "kind": kind, "service": service }),
    )
    .await;
    assert_eq!(status, 201, "link {service} to {kind}: {body}");
}

/// The state of the link of `service` to `kind`, as listed.
async fn state(app: &Application, org: &Org, kind: &str, service: &str) -> String {
    let (status, body) = doors::rest(
        app,
        &org.first,
        command("data_access.links.index"),
        &json!({ "kind": kind, "service": service }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    body["links"][0]["state"].as_str().unwrap_or_default().to_owned()
}

/// `CE-<id>` of a catalog entity: the number is its `catalog_entities.id`.
async fn artifact(reference: &str) -> String {
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference))
        .await
        .unwrap()
        .expect("the entity is stored");
    format!("CE-{}", row.id)
}

/// `events.history` of `id` over REST as `user`.
async fn history(app: &Application, user: &User, id: &str) -> (u16, Value) {
    doors::rest(app, user, command("events.history"), &json!({ "reference": id })).await
}

/// The connection events of `reference`'s history, oldest first, as `user`
/// reads them; the history must answer.
async fn link_events(app: &Application, user: &User, reference: &str) -> Vec<Value> {
    let id = artifact(reference).await;
    let (status, body) = history(app, user, &id).await;
    assert_eq!(status, 200, "the history of {id} answers: {body}");
    let mut events: Vec<Value> = body["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|event| event["action"] == SUSPENDED || event["action"] == RESUMED)
        .collect();
    events.reverse();
    events
}

/// The action and kind of each event, oldest first.
fn actions(events: &[Value]) -> Vec<(String, String)> {
    events
        .iter()
        .map(|event| {
            let values = if event["action"] == SUSPENDED {
                &event["after"]
            } else {
                &event["before"]
            };
            (
                event["action"].as_str().unwrap_or_default().to_owned(),
                values["kind"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn pair(action: &str, kind: &str) -> (String, String) {
    (action.to_owned(), kind.to_owned())
}

/// The platform itself suspended or resumed the link.
fn assert_by_the_platform(event: &Value) {
    assert_eq!(event["actor"], json!({ "kind": "system" }), "{event}");
    assert_eq!(event["source"], "platform", "{event}");
    assert_eq!(event["values_hidden"], false, "{event}");
}

/// A suspension of the link to `kind` whose reason names `class`.
fn assert_suspended(event: &Value, kind: &str, class: &str) {
    assert_eq!(event["action"], SUSPENDED, "{event}");
    assert_by_the_platform(event);
    assert_eq!(event["before"], Value::Null, "{event}");
    assert_eq!(event["after"]["kind"], kind, "{event}");
    let reason = event["after"]["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(class), "the reason names {class}: {event}");
    assert!(reason.contains(kind), "the reason names {kind}: {event}");
}

/// A resumption of the link to `kind` that was suspended for a reason
/// naming `class`.
fn assert_resumed(event: &Value, kind: &str, class: &str) {
    assert_eq!(event["action"], RESUMED, "{event}");
    assert_by_the_platform(event);
    assert_eq!(event["before"]["kind"], kind, "{event}");
    assert!(
        event["before"]["reason"]
            .as_str()
            .is_some_and(|reason| reason.contains(class)),
        "the reason it was suspended for: {event}"
    );
    assert_eq!(event["after"], json!({ "kind": kind }), "{event}");
}

#[laravel::test]
async fn a_raised_data_class_appends_one_suspension_with_kind_and_reason(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    link(&app, &org, "gitlab", OPAC).await;
    assert_eq!(link_events(&app, &org.lead, OPAC).await, Vec::<Value>::new());

    set_class(&app, &org, OPAC, "V3").await;
    assert_eq!(state(&app, &org, "gitlab", OPAC).await, "suspended");
    let events = link_events(&app, &org.lead, OPAC).await;
    assert_eq!(actions(&events), [pair(SUSPENDED, "gitlab")], "{events:?}");
    assert_suspended(&events[0], "gitlab", "V3");
    assert_eq!(
        link_events(&app, &org.lead, PORTAL).await,
        Vec::<Value>::new(),
        "only the raised service has the event"
    );
}

#[laravel::test]
async fn a_lowered_data_class_appends_one_resumption(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    link(&app, &org, "gitlab", OPAC).await;
    set_class(&app, &org, OPAC, "V3").await;

    set_class(&app, &org, OPAC, "V2").await;
    assert_eq!(state(&app, &org, "gitlab", OPAC).await, "linked");
    let events = link_events(&app, &org.lead, OPAC).await;
    assert_eq!(
        actions(&events),
        [pair(SUSPENDED, "gitlab"), pair(RESUMED, "gitlab")],
        "{events:?}"
    );
    assert_resumed(&events[1], "gitlab", "V3");
}

#[laravel::test]
async fn a_refresh_without_change_appends_nothing_and_a_new_reason_appends_again(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V1").await;
    clear(&app, &org, "grafana", "V1").await;
    link(&app, &org, "grafana", PORTAL).await;
    link(&app, &org, "gitlab", PORTAL).await;

    set_class(&app, &org, PORTAL, "V2").await;
    assert_eq!(state(&app, &org, "grafana", PORTAL).await, "suspended");
    assert_eq!(state(&app, &org, "gitlab", PORTAL).await, "linked", "V2 fits gitlab");
    let first = link_events(&app, &org.lead, PORTAL).await;
    assert_eq!(actions(&first), [pair(SUSPENDED, "grafana")], "{first:?}");
    assert_suspended(&first[0], "grafana", "V2");

    // Nothing changes: no event, whichever refresh runs and how often.
    for _ in 0..2 {
        links::refresh_service(PORTAL, InformationClass::V2).await.unwrap();
        links::refresh_kind("grafana").await.unwrap();
        links::refresh_kind("gitlab").await.unwrap();
    }
    set_class(&app, &org, PORTAL, "V2").await;
    assert_eq!(link_events(&app, &org.lead, PORTAL).await, first, "nothing appended");

    // Still suspended, for a new reason: a second suspension. The link to
    // gitlab is suspended now too.
    set_class(&app, &org, PORTAL, "V3").await;
    let events = link_events(&app, &org.lead, PORTAL).await;
    let mut tail = actions(&events[1..]);
    tail.sort();
    assert_eq!(
        tail,
        [pair(SUSPENDED, "gitlab"), pair(SUSPENDED, "grafana")],
        "{events:?}"
    );
    let grafana = events[1..]
        .iter()
        .find(|event| event["after"]["kind"] == "grafana")
        .unwrap();
    assert_suspended(grafana, "grafana", "V3");
}

#[laravel::test]
async fn a_changed_clearance_appends_suspension_and_resumption(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V1").await;
    clear(&app, &org, "grafana", "V2").await;
    link(&app, &org, "grafana", OPAC).await;
    link(&app, &org, "grafana", PORTAL).await;

    // Lowered: applies at once and suspends the OPAC only.
    assert_eq!(clear_by(&app, &org.first, "grafana", "V1").await, "cleared");
    assert_eq!(state(&app, &org, "grafana", OPAC).await, "suspended");
    let events = link_events(&app, &org.lead, OPAC).await;
    assert_eq!(actions(&events), [pair(SUSPENDED, "grafana")], "{events:?}");
    assert_suspended(&events[0], "grafana", "V1");
    assert_eq!(
        link_events(&app, &org.lead, PORTAL).await,
        Vec::<Value>::new(),
        "V1 fits V1: nothing happened to the portal's link"
    );

    // A raise asked for by one person changes nothing yet.
    assert_eq!(clear_by(&app, &org.first, "grafana", "V2").await, "requested");
    assert_eq!(link_events(&app, &org.lead, OPAC).await.len(), 1);

    // Applied by the second: resumes.
    assert_eq!(clear_by(&app, &org.second, "grafana", "V2").await, "cleared");
    assert_eq!(state(&app, &org, "grafana", OPAC).await, "linked");
    let events = link_events(&app, &org.lead, OPAC).await;
    assert_eq!(
        actions(&events),
        [pair(SUSPENDED, "grafana"), pair(RESUMED, "grafana")],
        "{events:?}"
    );
    assert_resumed(&events[1], "grafana", "V1");
}

/// The catalog is read by every account; an entity whose entry class the
/// zone does not admit (V3 code in zone N) is read by nobody here. Its
/// history then answers exactly as for a CE ID that does not exist.
#[laravel::test]
async fn whoever_may_not_read_the_entity_gets_the_answer_of_an_unknown_id(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    link(&app, &org, "gitlab", OPAC).await;
    set_class(&app, &org, OPAC, "V3").await;
    let id = artifact(OPAC).await;
    let number: u64 = id.trim_start_matches("CE-").parse().unwrap();
    let unknown = format!("CE-{}", number + 100_000);

    // Readable: every account sees the history, the stranger too.
    for user in [&org.lead, &org.stranger] {
        assert_eq!(link_events(&app, user, OPAC).await.len(), 1);
    }
    let (status, body) = history(&app, &org.stranger, &id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["badge"]["id"], id, "{body}");

    if app::zones::ZONE.admits(InformationClass::V3) {
        return;
    }
    set_values(&app, &org, OPAC, "V3", "V3").await;
    let (status, _) = doors::rest(&app, &org.lead, command("software_catalog.show"), &at(OPAC)).await;
    assert_eq!(status, 404, "the zone does not show the entity");
    for user in [&org.lead, &org.stranger] {
        let hidden = history(&app, user, &id).await;
        let missing = history(&app, user, &unknown).await;
        assert_eq!(hidden.0, 404, "{hidden:?}");
        assert_eq!(hidden, missing, "a hidden entity is told apart from none");
    }
}

#[laravel::test]
async fn the_entity_page_names_its_artifact_id(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    let id = artifact(OPAC).await;
    let other = artifact(PORTAL).await;
    assert_ne!(id, other);

    let (status, body) = doors::rest(&app, &org.lead, command("software_catalog.show"), &at(OPAC)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["artifact"], id, "the page links the history of {id}: {body}");
    let (status, body) = doors::tool(&app, &org.lead, command("software_catalog.show"), &at(PORTAL)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["artifact"], other, "MCP answers alike: {body}");

    // The ID the page names is the one the history answers for.
    let (status, body) = history(&app, &org.lead, &id).await;
    assert_eq!(status, 200, "{body}");
}

/// A flag hides an artifact only through doors that check flags; the
/// catalog's doors do not yet (#860), so a flag would hide nothing. It is
/// refused, and the entity stays readable.
#[laravel::test]
async fn a_catalog_entry_cannot_be_flagged_yet(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    let id = artifact(OPAC).await;

    let (status, body) = doors::rest(
        &app,
        &org.stranger,
        command("v4.flags.store"),
        &json!({ "reference": id }),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body.to_string().contains("#860"),
        "the refusal names the follow-up: {body}"
    );
    let (status, body) = doors::rest(&app, &org.lead, command("software_catalog.show"), &at(OPAC)).await;
    assert_eq!(status, 200, "still readable: {body}");

    // An ID that does not exist stays an unknown ID, not a refusal.
    let number: u64 = id.trim_start_matches("CE-").parse().unwrap();
    let unknown = format!("CE-{}", number + 100_000);
    let (status, _) = doors::rest(
        &app,
        &org.stranger,
        command("v4.flags.store"),
        &json!({ "reference": unknown }),
    )
    .await;
    assert_eq!(status, 404);
}

/// The badge carries the entry's own class (not the type's highest) and
/// the page path. Catalog names admit only characters that `encode` leaves
/// alone, so the encoding itself is covered by its unit test.
#[laravel::test]
async fn the_badge_has_the_class_of_the_entry_and_an_encoded_path(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V1").await;
    let id = artifact(OPAC).await;
    let (status, body) = history(&app, &org.lead, &id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["badge"]["class"], "V1", "code class V1 governs the entry: {body}");
    assert_eq!(body["badge"]["url"], "/catalog/system/default/opac", "{body}");
}

/// An entity removed from its source and read again is a new row with a
/// new ID: the old history is gone like an unknown ID, and the new one
/// starts empty. Clearing a link whose service is gone must not fail.
#[laravel::test]
async fn a_removed_and_read_again_entity_gets_a_new_id_and_an_empty_history(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    clear(&app, &org, "gitlab", "V2").await;
    link(&app, &org, "gitlab", OPAC).await;
    let old = artifact(OPAC).await;

    // The source now holds the portal only.
    let portal = ulb_bundle_software_catalog::read_file(CATALOG)
        .unwrap()
        .entities
        .into_iter()
        .filter(|entity| entity.reference.to_string() == PORTAL)
        .collect::<Vec<_>>();
    store_source("demo:link-history", &portal).await.unwrap();

    // The key holders lower the clearance: the link is suspended, no 500.
    assert_eq!(clear_by(&app, &org.first, "gitlab", "V1").await, "cleared");
    assert_eq!(state(&app, &org, "gitlab", OPAC).await, "suspended");

    // The full catalog again.
    catalog(&org, "V2", "V2").await;
    let new = artifact(OPAC).await;
    assert_ne!(new, old, "a row read again gets a new ID");
    let unknown = format!("CE-{}", old.trim_start_matches("CE-").parse::<u64>().unwrap() + 100_000);
    let gone = history(&app, &org.lead, &old).await;
    assert_eq!(gone.0, 404, "{gone:?}");
    assert_eq!(
        gone,
        history(&app, &org.lead, &unknown).await,
        "the old ID answers as an unknown one"
    );
    let (status, body) = history(&app, &org.lead, &new).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(link_events(&app, &org.lead, OPAC).await, Vec::<Value>::new());
}
