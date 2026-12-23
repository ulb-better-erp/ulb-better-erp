//! Links of catalog services to connections (#369 part 2, DAC-01, INT-01,
//! INT-04; `okf/architecture/data-access.md` section 3): every declared
//! connection kind is listed and clearable; a service is linked to a kind
//! only while its data class fits the clearance; a raised class or a
//! lowered clearance suspends a link on every door (outbox per service,
//! the Grafana read, the MCP answer) and it resumes when the classes fit;
//! the decision is taken live at every transfer, never from the stored
//! state. REST and MCP answer alike, except where the MCP door itself is
//! the connection that holds.
//!
//! The catalog of these tests: the systems `opac` and `portal`, owned by
//! the team `Team`, whose lead edits their extra information through the
//! real path (`software_catalog.meta.update`, so the `DataClassListener`s
//! run). Grafana is a fake transport, as in `tests/metrics_reports.rs`.

mod doors;

use app::bundles::software_catalog::{meta, store_source};
use app::http::webhooks::Webhook;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::connections::answers::service_answers;
use app::outbox::connections::links::held_for;
use app::outbox::connections::{self, GITLAB, MCP_CLIENT, ScheduledFlow};
use app::outbox::{Connection, OutboxHandler};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_bundle_metrics_reports::grafana;
use ulb_core::InformationClass;
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

const OPAC: &str = "system:default/opac";
const PORTAL: &str = "system:default/portal";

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

/// The root with two holders of the clearing key and a member without it;
/// the team below it whose lead manages the catalog entries.
struct Org {
    first: User,
    second: User,
    stranger: User,
    lead: User,
    /// A second lead of Team: approves class changes from or to V3 (CLS-01.7).
    co_lead: User,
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
    let co_lead = member(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, co_lead.id, team.id)
        .await
        .unwrap();
    let second = holders.pop().unwrap();
    let first = holders.pop().unwrap();
    Org {
        first,
        second,
        stranger,
        lead,
        co_lead,
        team,
    }
}

/// The values of the extra information with data class `class`.
fn values(org: &Org, class: &str) -> Value {
    json!({
        "confidentiality_data": class,
        "confidentiality_code": "V1",
        "confidentiality_docs": "V1",
        "owning_unit": org.team.id,
    })
}

/// Stores the catalog; `opac` and `portal` start with the given data
/// classes (stored directly, as a sync or the demo would).
async fn catalog(org: &Org, opac: &str, portal: &str) {
    let entities = ulb_bundle_software_catalog::read_file(CATALOG).unwrap().entities;
    store_source("demo:dac-links", &entities).await.unwrap();
    for (reference, class) in [(OPAC, opac), (PORTAL, portal)] {
        let stored = values(org, class).as_object().cloned().unwrap();
        meta::store(reference, &stored).await.unwrap();
    }
}

fn at(reference: &str) -> Value {
    let (kind, rest) = reference.split_once(':').unwrap();
    let (namespace, name) = rest.split_once('/').unwrap();
    json!({ "kind": kind, "namespace": namespace, "name": name })
}

/// Changes the data class of `reference` the way a person does: through
/// `software_catalog.meta.update`, so every `DataClassListener` runs.
async fn set_class(app: &Application, org: &Org, reference: &str, class: &str) {
    let mut input = at(reference);
    input["values"] = values(org, class);
    let (status, body) = doors::rest(app, &org.lead, command("software_catalog.meta.update"), &input).await;
    assert_eq!(status, 200, "{reference} to {class}: {body}");
    if body["meta"]["pending"].is_object() {
        // From or to V3: the second lead approves (CLS-01.7).
        let (status, body) = doors::rest(
            app,
            &org.co_lead,
            command("software_catalog.meta.approve"),
            &at(reference),
        )
        .await;
        assert_eq!(status, 200, "{reference} to {class} approved: {body}");
    }
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// Calls `name` through both doors with the same input and requires the
/// same status; returns the REST answer.
async fn both(app: &Application, user: &User, name: &str, input: Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), &input).await;
    let tool = doors::tool(app, user, command(name), &input).await;
    assert_eq!(rest.0, tool.0, "{name}: REST {rest:?}, MCP {tool:?}");
    rest
}

/// Sets the clearance of `kind` the way the key holders do: the first asks
/// (or lowers), the second applies a raise (or keeps).
async fn clear(app: &Application, org: &Org, kind: &str, class: &str) {
    for user in [&org.first, &org.second] {
        let (status, body) = both(
            app,
            user,
            "data_access.connections.clear",
            json!({ "kind": kind, "class": class }),
        )
        .await;
        assert_eq!(status, 200, "{body}");
    }
    assert_eq!(connections::cleared(kind).await.unwrap().label(), class);
}

async fn link(app: &Application, org: &Org, kind: &str, service: &str) {
    let (status, body) = both(
        app,
        &org.first,
        "data_access.links.store",
        json!({ "kind": kind, "service": service }),
    )
    .await;
    assert_eq!(status, 201, "link {service} to {kind}: {body}");
}

/// The link of `service` to `kind` as `data_access.links.index` lists it.
async fn listed(app: &Application, org: &Org, kind: &str, service: &str) -> Value {
    let (status, body) = both(
        app,
        &org.first,
        "data_access.links.index",
        json!({ "kind": kind, "service": service }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let links = body["links"].as_array().cloned().unwrap_or_default();
    assert_eq!(links.len(), 1, "exactly the asked link: {body}");
    links[0].clone()
}

async fn state(app: &Application, org: &Org, kind: &str, service: &str) -> String {
    listed(app, org, kind, service).await["state"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A Grafana that answers every instant query and records what it was asked.
struct FakeGrafana {
    seen: std::sync::Mutex<Vec<String>>,
}

impl FakeGrafana {
    fn new() -> Self {
        Self {
            seen: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The services asked for since the last call, sorted.
    fn asked(&self) -> Vec<String> {
        let seen = std::mem::take(&mut *self.seen.lock().unwrap());
        ["opac", "portal"]
            .into_iter()
            .filter(|name| {
                seen.iter()
                    .any(|path| path.contains(&format!("service%3D%22{name}%22")))
            })
            .map(str::to_owned)
            .collect()
    }
}

impl grafana::Transport for FakeGrafana {
    fn get(&self, path: &str) -> impl std::future::Future<Output = Result<(u16, Value), String>> + Send {
        self.seen.lock().unwrap().push(path.to_owned());
        std::future::ready(Ok((
            200,
            json!({ "status": "success", "data": { "resultType": "vector", "result": [{ "metric": {}, "value": [1, "0.99"] }] } }),
        )))
    }
}

fn grafana_settings() -> grafana::Settings {
    grafana::check(
        grafana::Raw {
            url: Some("https://grafana.example.test"),
            token_file: Some("/run/secrets/grafana"),
            datasource: Some("prom"),
            availability: Some("avg_over_time(probe_success{service=\"$service\"}[90d])"),
            response_time: Some("latency_seconds{service=\"$service\"}"),
        },
        true,
    )
    .unwrap()
    .unwrap()
}

async fn read_grafana(fake: &FakeGrafana) -> app::bundles::metrics_reports::grafana::Report {
    app::bundles::metrics_reports::grafana::read(fake, &grafana_settings())
        .await
        .unwrap()
}

/// The MCP answer of `software_catalog.show` for `reference`.
async fn mcp_show(app: &Application, user: &User, reference: &str) -> (u16, Value) {
    doors::tool(app, user, command("software_catalog.show"), &at(reference)).await
}

/// `suspended_connections` of the catalog list's row for `reference`.
async fn suspended_in_list(app: &Application, user: &User, reference: &str) -> Value {
    let (status, list) = doors::rest(app, user, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{list}");
    list["entities"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["ref"] == reference)
        .map(|row| row["suspended_connections"].clone())
        .unwrap_or_else(|| panic!("{reference} not listed: {list}"))
}

/// The connections on the service page (`software_catalog.show`).
async fn shown_connections(app: &Application, user: &User, reference: &str) -> Vec<Value> {
    let (status, body) = doors::rest(app, user, command("software_catalog.show"), &at(reference)).await;
    assert_eq!(status, 200, "{body}");
    body["connections"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("the service page names its connections: {body}"))
}

/// Every external connection kind declared anywhere: outbox handlers,
/// scheduled flows, webhooks and the MCP door.
fn declared_kinds() -> Vec<&'static str> {
    let external = |connection: Connection| match connection {
        Connection::External { kind, .. } => Some(kind),
        Connection::Internal => None,
    };
    let mut kinds: Vec<&'static str> = inventory::iter::<OutboxHandler>
        .into_iter()
        .filter_map(|handler| external(handler.connection))
        .chain(
            inventory::iter::<ScheduledFlow>
                .into_iter()
                .filter_map(|flow| external(flow.connection)),
        )
        .chain(
            inventory::iter::<Webhook>
                .into_iter()
                .filter_map(|hook| external(hook.connection)),
        )
        .chain(external(MCP_CLIENT))
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

/// Found in #369: `kinds()` read only the outbox handlers, so `grafana`
/// (declared by a scheduled flow) was not listed and could never be
/// cleared. Every declared kind, from whichever inventory, is listed and
/// clearable.
#[laravel::test]
async fn every_declared_connection_kind_is_listed_and_clearable(app: Application) {
    let org = org().await;
    let declared = declared_kinds();
    for kind in ["grafana", "gitlab", "mail", "mcp-client"] {
        assert!(declared.contains(&kind), "the scan finds {kind}: {declared:?}");
    }
    let kinds = connections::kinds();
    let (status, list) = both(&app, &org.first, "data_access.connections.index", json!({})).await;
    assert_eq!(status, 200, "{list}");
    for kind in &declared {
        assert!(kinds.contains(kind), "kinds() misses `{kind}`: {kinds:?}");
        assert!(
            list["connections"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|row| row["kind"] == *kind),
            "the index misses `{kind}`: {list}"
        );
        // Keeping the current class applies at once: never 404.
        let current = connections::cleared(kind).await.unwrap();
        let (status, body) = both(
            &app,
            &org.first,
            "data_access.connections.clear",
            json!({ "kind": kind, "class": current.label() }),
        )
        .await;
        assert_eq!((status, &body["status"]), (200, &json!("cleared")), "{kind}: {body}");
    }
}

/// The MCP door answered intranet data before the rule; it starts at V2
/// like GitLab and mail.
#[laravel::test]
async fn the_mcp_door_is_a_connection_cleared_for_intranet_data(_app: Application) {
    assert_eq!(
        MCP_CLIENT,
        Connection::External {
            kind: "mcp-client",
            carries: InformationClass::V2
        }
    );
    assert_eq!(connections::cleared("mcp-client").await.unwrap(), InformationClass::V2);
    assert!(connections::kinds().contains(&"mcp-client"));
}

#[laravel::test]
async fn a_service_is_linked_only_up_to_the_clearance_of_the_connection(app: Application) {
    let org = org().await;
    catalog(&org, "V1", "V2").await;
    // A kind that was not sent to before the rule starts at V1.
    assert_eq!(connections::cleared("grafana").await.unwrap(), InformationClass::V1);

    let (status, body) = both(
        &app,
        &org.first,
        "data_access.links.store",
        json!({ "kind": "grafana", "service": PORTAL }),
    )
    .await;
    assert_eq!(status, 422, "V2 data, cleared for V1: {body}");
    let message = body["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("V2") && message.contains("V1"),
        "names both classes: {message}"
    );

    let input = json!({ "kind": "grafana", "service": OPAC });
    let (status, body) = doors::rest(&app, &org.first, command("data_access.links.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (&body["kind"], &body["service"], &body["state"]),
        (&json!("grafana"), &json!(OPAC), &json!("linked")),
        "{body}"
    );
    // The same link again: unchanged, not a second row.
    let (status, again) = doors::rest(&app, &org.first, command("data_access.links.store"), &input).await;
    assert_eq!(status, 200, "{again}");
    let (status, _) = doors::tool(&app, &org.first, command("data_access.links.store"), &input).await;
    assert!(status < 300, "MCP too: {status}");
    let rows = db::query!("SELECT count(*) FROM data_connection_links WHERE kind = 'grafana'")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(rows, Some(1));

    let link = listed(&app, &org, "grafana", OPAC).await;
    assert_eq!(link["state"], "linked", "{link}");
    assert_eq!(link["data_class"], "V1", "{link}");
    assert_eq!(link["cleared_up_to"], "V1", "{link}");
    assert_eq!(link["suspended_since"], Value::Null, "{link}");
    assert_eq!(link["reason"], Value::Null, "{link}");

    // Unknown kind, unknown entity: 404.
    let (status, _) = both(
        &app,
        &org.first,
        "data_access.links.store",
        json!({ "kind": "nirgends", "service": OPAC }),
    )
    .await;
    assert_eq!(status, 404);
    let (status, _) = both(
        &app,
        &org.first,
        "data_access.links.store",
        json!({ "kind": "grafana", "service": "system:default/nothing" }),
    )
    .await;
    assert_eq!(status, 404);

    // Unlinking: 200 on each door (a removal changes the state, so each
    // door gets its own link), then 404 on both for a link that is not there.
    let destroy = command("data_access.links.destroy");
    let (status, body) = doors::rest(&app, &org.first, destroy, &input).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = doors::rest(&app, &org.first, command("data_access.links.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = doors::tool(&app, &org.first, destroy, &input).await;
    assert_eq!(status, 200, "{body}");
    let (status, _) = both(&app, &org.first, "data_access.links.destroy", input.clone()).await;
    assert_eq!(status, 404);
}

#[laravel::test]
async fn v3_is_never_linked_in_zone_n_whatever_a_row_says(app: Application) {
    if cfg!(feature = "zone-v3") {
        return;
    }
    let org = org().await;
    catalog(&org, "V3", "V1").await;
    // A row cleared for V3 cannot come from the commands in zone N; even
    // so, the zone decides.
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('gitlab', 'V3', {now}, {now})
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to"
    )
    .statement()
    .await
    .unwrap();
    let (status, body) = both(
        &app,
        &org.first,
        "data_access.links.store",
        json!({ "kind": "gitlab", "service": OPAC }),
    )
    .await;
    assert_eq!(status, 422, "zone N transfers no V3: {body}");
    // And a link written past the command holds at every transfer.
    db::query!(
        "INSERT INTO data_connection_links (kind, service, created_at, updated_at) VALUES ('gitlab', {OPAC}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    let held = held_for(GITLAB, OPAC).await;
    assert!(held.is_some_and(|reason| reason.starts_with("held:")));
}

#[laravel::test]
async fn only_key_holders_at_the_root_see_and_change_links(app: Application) {
    let org = org().await;
    catalog(&org, "V1", "V1").await;
    for user in [&org.stranger, &org.lead] {
        let (status, _) = both(&app, user, "data_access.links.index", json!({})).await;
        assert_eq!(status, 403);
        let (status, _) = both(
            &app,
            user,
            "data_access.links.store",
            json!({ "kind": "gitlab", "service": OPAC }),
        )
        .await;
        assert_eq!(status, 403);
    }
    link(&app, &org, "gitlab", OPAC).await;
    let (status, _) = both(
        &app,
        &org.stranger,
        "data_access.links.destroy",
        json!({ "kind": "gitlab", "service": OPAC }),
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(state(&app, &org, "gitlab", OPAC).await, "linked", "still there");
    // No persons stored or shown.
    let (_, body) = both(&app, &org.first, "data_access.links.index", json!({})).await;
    for row in body["links"].as_array().into_iter().flatten() {
        let keys: Vec<&String> = row.as_object().unwrap().keys().collect();
        assert!(
            keys.iter().all(|key| !key.ends_with("_by") && !key.contains("user")),
            "{row}"
        );
    }
}

/// The acceptance criterion of #369: a raised class suspends every link
/// above it, on every door; lowering it again resumes them.
#[laravel::test]
async fn a_raised_class_suspends_every_link_above_it_on_every_door(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    clear(&app, &org, "grafana", "V2").await;
    link(&app, &org, "grafana", OPAC).await;
    link(&app, &org, "grafana", PORTAL).await;
    link(&app, &org, "gitlab", OPAC).await;
    let fake = FakeGrafana::new();

    // Everything fits: data moves on every door.
    assert_eq!(held_for(GITLAB, OPAC).await, None);
    assert_eq!(
        held_for(app::bundles::metrics_reports::grafana::GRAFANA, OPAC).await,
        None
    );
    let report = read_grafana(&fake).await;
    assert_eq!((report.services, report.held), (2, 0), "{report:?}");
    assert_eq!(fake.asked(), ["opac", "portal"]);
    assert_eq!(mcp_show(&app, &org.lead, OPAC).await.0, 200);
    assert_eq!(suspended_in_list(&app, &org.lead, OPAC).await, 0);

    // The data class of the OPAC goes up to V3: above every clearance.
    set_class(&app, &org, OPAC, "V3").await;
    for kind in ["grafana", "gitlab"] {
        let link = listed(&app, &org, kind, OPAC).await;
        assert_eq!(link["state"], "suspended", "{kind}: {link}");
        assert!(link["suspended_since"].is_i64(), "{kind}: {link}");
        assert!(
            link["reason"].as_str().is_some_and(|reason| reason.contains("V3")),
            "{kind}: {link}"
        );
        assert_eq!(link["data_class"], "V3", "{link}");
    }
    assert_eq!(
        state(&app, &org, "grafana", PORTAL).await,
        "linked",
        "only the raised service"
    );
    // Outbox per service.
    let held = held_for(GITLAB, OPAC).await;
    assert!(
        held.as_deref().is_some_and(|reason| reason.starts_with("held:")),
        "{held:?}"
    );
    assert!(
        held_for(GITLAB, PORTAL).await.is_some(),
        "portal is not linked to gitlab"
    );
    // Grafana read: the OPAC is not asked.
    let report = read_grafana(&fake).await;
    assert_eq!((report.services, report.held), (1, 1), "{report:?}");
    assert_eq!(fake.asked(), ["portal"]);
    // MCP answer: refused, the platform's own page still shows it.
    let (status, body) = mcp_show(&app, &org.lead, OPAC).await;
    assert_eq!(status, 403, "{body}");
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|message| message.starts_with("held:")),
        "{body}"
    );
    assert_eq!(
        mcp_show(&app, &org.lead, PORTAL).await.0,
        200,
        "another service still answers"
    );
    // Shown as a problem on the service page and in the list, to whoever
    // sees the service.
    for user in [&org.lead, &org.stranger] {
        let shown = shown_connections(&app, user, OPAC).await;
        let grafana = shown
            .iter()
            .find(|row| row["kind"] == "grafana")
            .cloned()
            .unwrap_or_default();
        assert_eq!(grafana["state"], "suspended", "{shown:?}");
        assert!(
            grafana["reason"].as_str().is_some_and(|reason| !reason.is_empty()),
            "{shown:?}"
        );
        assert_eq!(suspended_in_list(&app, user, OPAC).await, 2);
        assert_eq!(suspended_in_list(&app, user, PORTAL).await, 0);
    }

    // Back to V2: every link resumes, nothing was deleted.
    set_class(&app, &org, OPAC, "V2").await;
    for kind in ["grafana", "gitlab"] {
        let link = listed(&app, &org, kind, OPAC).await;
        assert_eq!(link["state"], "linked", "{kind}: {link}");
        assert_eq!(link["suspended_since"], Value::Null, "{kind}: {link}");
        assert_eq!(link["reason"], Value::Null, "{kind}: {link}");
    }
    assert_eq!(held_for(GITLAB, OPAC).await, None);
    let report = read_grafana(&fake).await;
    assert_eq!((report.services, report.held), (2, 0), "{report:?}");
    assert_eq!(fake.asked(), ["opac", "portal"]);
    assert_eq!(mcp_show(&app, &org.lead, OPAC).await.0, 200);
    assert_eq!(suspended_in_list(&app, &org.lead, OPAC).await, 0);
    let shown = shown_connections(&app, &org.lead, OPAC).await;
    assert!(shown.iter().all(|row| row["state"] == "linked"), "{shown:?}");
}

#[laravel::test]
async fn a_lowered_clearance_suspends_and_an_applied_raise_resumes(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V1").await;
    clear(&app, &org, "grafana", "V2").await;
    link(&app, &org, "grafana", OPAC).await;
    link(&app, &org, "grafana", PORTAL).await;
    let grafana = app::bundles::metrics_reports::grafana::GRAFANA;

    let (_, body) = both(
        &app,
        &org.first,
        "data_access.connections.clear",
        json!({ "kind": "grafana", "class": "V1" }),
    )
    .await;
    assert_eq!(body["status"], "cleared", "lowering applies at once: {body}");
    let link = listed(&app, &org, "grafana", OPAC).await;
    assert_eq!(link["state"], "suspended", "{link}");
    assert!(link["suspended_since"].is_i64(), "{link}");
    assert_eq!(link["cleared_up_to"], "V1", "{link}");
    assert_eq!(state(&app, &org, "grafana", PORTAL).await, "linked", "V1 fits V1");
    assert!(held_for(grafana, OPAC).await.is_some());

    // A raise asked for by one person changes nothing yet.
    let (_, body) = both(
        &app,
        &org.first,
        "data_access.connections.clear",
        json!({ "kind": "grafana", "class": "V2" }),
    )
    .await;
    assert_eq!(body["status"], "requested", "{body}");
    assert_eq!(state(&app, &org, "grafana", OPAC).await, "suspended");
    assert!(held_for(grafana, OPAC).await.is_some());

    // Applied by the second person: resumes.
    let (_, body) = both(
        &app,
        &org.second,
        "data_access.connections.clear",
        json!({ "kind": "grafana", "class": "V2" }),
    )
    .await;
    assert_eq!(body["status"], "cleared", "{body}");
    let link = listed(&app, &org, "grafana", OPAC).await;
    assert_eq!(link["state"], "linked", "{link}");
    assert_eq!(link["suspended_since"], Value::Null, "{link}");
    assert_eq!(held_for(grafana, OPAC).await, None);
}

/// The stored suspension is for the people; the transfer asks the current
/// classes. A stale row never lets data through, and never stops data
/// that fits.
#[laravel::test]
async fn held_for_is_decided_live_never_from_the_stored_state(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    link(&app, &org, "gitlab", OPAC).await;
    assert_eq!(held_for(GITLAB, OPAC).await, None);

    // Stored as suspended although the classes fit: data moves.
    let now = laravel::now().timestamp();
    db::query!(
        "UPDATE data_connection_links SET suspended_since = {now}, reason = 'stale' WHERE kind = 'gitlab' AND service = {OPAC}"
    )
    .update()
    .await
    .unwrap();
    assert_eq!(held_for(GITLAB, OPAC).await, None, "the classes fit");

    // The class raised past every listener (a direct store): the row still
    // says linked, the transfer is held all the same.
    db::query!(
        "UPDATE data_connection_links SET suspended_since = NULL, reason = NULL WHERE kind = 'gitlab' AND service = {OPAC}"
    )
    .update()
    .await
    .unwrap();
    let raised = values(&org, "V3").as_object().cloned().unwrap();
    meta::store(OPAC, &raised).await.unwrap();
    assert_eq!(state(&app, &org, "gitlab", OPAC).await, "linked", "stale on purpose");
    let held = held_for(GITLAB, OPAC).await;
    assert!(
        held.as_deref().is_some_and(|reason| reason.starts_with("held:")),
        "{held:?}"
    );

    // A kind not cleared for its data holds every service (the kind-level
    // reason comes first).
    let dactest = Connection::External {
        kind: "dactest-links",
        carries: InformationClass::V2,
    };
    assert!(held_for(dactest, PORTAL).await.is_some());
}

#[laravel::test]
async fn a_service_without_a_link_is_not_read_from_grafana(app: Application) {
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    clear(&app, &org, "grafana", "V2").await;
    link(&app, &org, "grafana", PORTAL).await;
    let held = held_for(app::bundles::metrics_reports::grafana::GRAFANA, OPAC).await;
    assert!(
        held.as_deref()
            .is_some_and(|reason| reason.starts_with("held:") && reason.contains("not linked")),
        "{held:?}"
    );
    let fake = FakeGrafana::new();
    let report = read_grafana(&fake).await;
    assert_eq!((report.services, report.held), (1, 1), "{report:?}");
    assert_eq!(fake.asked(), ["portal"]);
    let stored = db::query!("SELECT count(*) FROM metrics_service_health WHERE entity_ref = {OPAC}")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(stored, Some(0), "nothing stored for a held service");
}

/// The MCP door is the connection `mcp-client`: an answer of service data
/// obeys the service's class, any other answer counts as V2. REST is the
/// platform's own door and is not held.
#[laravel::test]
async fn the_mcp_door_answers_only_up_to_its_clearance(app: Application) {
    let org = org().await;
    catalog(&org, "V1", "V2").await;
    let (status, _) = doors::tool(&app, &org.lead, command("software_catalog.show"), &at(PORTAL)).await;
    assert_eq!(status, 200, "V2 data, the door is cleared for V2");

    // Lowered on REST: once lowered, the MCP door itself is held.
    let (status, body) = doors::rest(
        &app,
        &org.first,
        command("data_access.connections.clear"),
        &json!({ "kind": "mcp-client", "class": "V1" }),
    )
    .await;
    assert_eq!((status, &body["status"]), (200, &json!("cleared")), "{body}");
    // Service data above V1: refused on MCP, shown on REST.
    let (status, body) = mcp_show(&app, &org.lead, PORTAL).await;
    assert_eq!(status, 403, "{body}");
    assert!(
        body["message"].as_str().is_some_and(|m| m.starts_with("held:")),
        "{body}"
    );
    let (status, _) = doors::rest(&app, &org.lead, command("software_catalog.show"), &at(PORTAL)).await;
    assert_eq!(status, 200, "REST is not a connection");
    // Open data still answers.
    assert_eq!(mcp_show(&app, &org.lead, OPAC).await.0, 200);
    // An entity the catalog does not hold is 404 on both doors, not held:
    // the door tells nothing about what exists.
    let nothing = at("system:default/nothing");
    let rest = doors::rest(&app, &org.lead, command("software_catalog.show"), &nothing).await;
    let tool = doors::tool(&app, &org.lead, command("software_catalog.show"), &nothing).await;
    assert_eq!((rest.0, tool.0), (404, 404), "{tool:?}");
    // A write naming a held service does not run.
    let mut input = at(PORTAL);
    input["values"] = values(&org, "V1");
    let (status, _) = doors::tool(&app, &org.lead, command("software_catalog.meta.update"), &input).await;
    assert_eq!(status, 403);
    assert_eq!(
        app::bundles::software_catalog::data_class::data_class(PORTAL)
            .await
            .unwrap(),
        InformationClass::V2,
        "nothing stored"
    );
    // A command that names no service carries intranet data (V2).
    let (status, _) = doors::tool(&app, &org.first, command("data_access.connections.index"), &json!({})).await;
    assert_eq!(status, 403);
    let (status, _) = doors::rest(&app, &org.first, command("data_access.connections.index"), &json!({})).await;
    assert_eq!(status, 200);
}

/// A command whose answer is one service's data must say which service,
/// or the MCP door could not hold it: every command with a service in its
/// path declares a `ServiceAnswer`, and each declaration names a command
/// and finds the service in that command's input.
#[test]
fn every_command_about_one_service_names_the_service_for_the_mcp_door() {
    let answers = service_answers();
    let services: Vec<&Command> = app::registry::commands()
        .into_iter()
        .filter(|command| command.path.contains("{namespace}/{name}"))
        .collect();
    assert!(
        services.len() >= 5,
        "the catalog's show, docs, meta.update, change and metrics_reports.show: {:?}",
        services.iter().map(|command| command.name).collect::<Vec<_>>()
    );
    for command in &services {
        assert!(
            answers.iter().any(|answer| answer.command == command.name),
            "`{}` ({}) declares no ServiceAnswer",
            command.name,
            command.path
        );
    }
    for answer in &answers {
        let command = app::registry::command(answer.command)
            .unwrap_or_else(|| panic!("ServiceAnswer names no command `{}`", answer.command));
        let mut input = Map::new();
        let kind = if command.path.contains("{kind}") {
            input.insert("kind".to_owned(), json!("component"));
            "component"
        } else {
            "system"
        };
        input.insert("namespace".to_owned(), json!("default"));
        input.insert("name".to_owned(), json!("opac"));
        assert_eq!(
            (answer.service)(&input),
            Some(format!("{kind}:default/opac")),
            "{}",
            answer.command
        );
        assert_eq!((answer.service)(&Map::new()), None, "{}", answer.command);
    }
}

/// When and since when a link last changed, as stored.
async fn stamps(kind: &str, service: &str) -> (Option<i64>, i64) {
    let row = db::query!("SELECT * FROM data_connection_links WHERE kind = {kind} AND service = {service}")
        .select_one_as::<app::outbox::connections::links::DataConnectionLink>()
        .await
        .unwrap()
        .expect("the link");
    (
        row.suspended_since.map(|since| since.as_second()),
        row.updated_at.as_second(),
    )
}

#[laravel::test]
async fn a_refresh_that_changes_nothing_writes_nothing(app: Application) {
    use app::outbox::connections::links::{refresh_kind, refresh_service};
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    link(&app, &org, "gitlab", OPAC).await;
    clear(&app, &org, "grafana", "V2").await;
    link(&app, &org, "grafana", PORTAL).await;
    clear(&app, &org, "grafana", "V1").await;
    assert_eq!(state(&app, &org, "gitlab", OPAC).await, "linked");
    assert_eq!(state(&app, &org, "grafana", PORTAL).await, "suspended");
    let before = [stamps("gitlab", OPAC).await, stamps("grafana", PORTAL).await];
    assert!(before[1].0.is_some(), "suspended since a time");

    app.travel(120.seconds());
    for _ in 0..2 {
        refresh_kind("gitlab").await.unwrap();
        refresh_kind("grafana").await.unwrap();
        refresh_service(OPAC, InformationClass::V2).await.unwrap();
        refresh_service(PORTAL, InformationClass::V2).await.unwrap();
    }
    let after = [stamps("gitlab", OPAC).await, stamps("grafana", PORTAL).await];
    assert_eq!(before, after, "neither the state nor its time moves without a change");
}

#[laravel::test]
async fn a_suspended_link_takes_the_new_reason_and_keeps_its_time(app: Application) {
    use app::outbox::connections::links::refresh_service;
    let org = org().await;
    catalog(&org, "V2", "V2").await;
    clear(&app, &org, "grafana", "V2").await;
    link(&app, &org, "grafana", PORTAL).await;
    clear(&app, &org, "grafana", "V1").await;
    let reason = listed(&app, &org, "grafana", PORTAL).await["reason"].clone();
    assert!(reason.as_str().unwrap().contains("V2"), "{reason}");
    let (since, _) = stamps("grafana", PORTAL).await;

    app.travel(120.seconds());
    refresh_service(PORTAL, InformationClass::V3).await.unwrap();
    let row = listed(&app, &org, "grafana", PORTAL).await;
    assert_eq!(row["state"], "suspended", "{row}");
    assert!(
        row["reason"].as_str().unwrap().contains("V3"),
        "the reason follows the class: {row}"
    );
    assert_eq!(
        stamps("grafana", PORTAL).await.0,
        since,
        "still suspended since the first time"
    );
}
