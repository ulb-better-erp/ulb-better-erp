//! Lists over the MCP door (#835): the door is the connection
//! `mcp-client`, so a list command leaves out every entry whose catalog
//! service has a data class above the door's clearance. Before #835 only a
//! command with a `ServiceAnswer` (one service's data) was held at the
//! service's class; every list counted as V2, so `software_catalog.index`
//! and `metrics_reports.index` named a V3 service over MCP while `show` of
//! that service was held. REST is the platform's own interface and lists
//! everything the caller may see.
//!
//! The catalog of these tests: the systems `geheim-v3-q7k2` (data class V3)
//! and `offen-v2-q7k2` (V2), owned by a team below the root. The caller is
//! a member of the root with the role Administration (every key, so it
//! reads everything the platform shows).

mod admission;
mod doors;

use app::bundles::software_catalog::sync::{READ, SourceRow, put_source};
use app::bundles::software_catalog::{meta, store_source};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind};
use app::outbox::connections;
use app::outbox::connections::answers::service_lists;
use app::registry::{Command, Method};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::InformationClass;

/// The unique name of the V3 service: no other text of the platform
/// contains it, so any answer that does names the service.
const SECRET: &str = "geheim-v3-q7k2";
const SECRET_REF: &str = "system:default/geheim-v3-q7k2";
/// The V2 service, which the door (cleared for V2 from the start) carries.
const OPEN: &str = "offen-v2-q7k2";
const OPEN_REF: &str = "system:default/offen-v2-q7k2";

const CATALOG: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: geheim-v3-q7k2
spec:
  owner: team
---
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: offen-v2-q7k2
spec:
  owner: team
";

struct Org {
    first: User,
    /// A second administrator: approves a class change from or to V3,
    /// which waits for a second person (CLS-01.7).
    second: User,
    team: OrgUnit,
}

/// Two administrators at the root and a team below it that owns both
/// services; the services carry their data classes (stored directly, as a
/// sync or the demo would).
async fn org() -> Org {
    let root = admission::root().await;
    let kind = create!(OrgUnitKind {
        key: "team",
        label: "Team",
        isolated: false,
        owns_services: true
    })
    .await
    .expect("kind");
    let team = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind.id,
        name: "Team"
    })
    .await
    .expect("team");
    let entities = ulb_bundle_software_catalog::read_file(CATALOG)
        .expect("catalog")
        .entities;
    store_source("demo:mcp-lists", &entities).await.expect("catalog");
    let first = admission::member().await;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, first.id, root.id)
        .await
        .expect("role");
    let second = admission::member().await;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, second.id, root.id)
        .await
        .expect("role");
    let org = Org { first, second, team };
    for (reference, class) in [(SECRET_REF, "V3"), (OPEN_REF, "V2")] {
        let stored = values(&org, class);
        meta::store(reference, stored.as_object().expect("object"))
            .await
            .expect("meta");
    }
    org
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

fn names(body: &Value, service: &str) -> bool {
    body.to_string().contains(service)
}

/// The extra information of a service with data class `class`.
fn values(org: &Org, class: &str) -> Value {
    json!({
        "confidentiality_data": class,
        "confidentiality_code": "V1",
        "confidentiality_docs": "V1",
        "owning_unit": org.team.id,
    })
}

/// The catalog list over MCP leaves out the V3 service, with and without a
/// search for it, and still names the V2 service; REST names both.
#[laravel::test]
async fn the_catalog_list_over_mcp_leaves_out_a_service_above_the_door(app: Application) {
    let org = org().await;
    assert_eq!(connections::cleared("mcp-client").await.unwrap(), InformationClass::V2);

    // The door already holds the service's own page.
    let at = json!({ "kind": "system", "namespace": "default", "name": SECRET });
    let (status, body) = doors::tool(&app, &org.first, command("software_catalog.show"), &at).await;
    assert_eq!(status, 403, "show of a V3 service is held over MCP: {body}");

    for input in [json!({}), json!({ "q": "geheim" }), json!({ "kind": "system" })] {
        let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &input).await;
        assert_eq!(status, 200, "{input}: {rest}");
        assert!(
            names(&rest, SECRET),
            "REST is not a connection and lists V3 ({input}): {rest}"
        );
        let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &input).await;
        assert_eq!(status, 200, "the list still answers over MCP ({input}): {mcp}");
        assert!(
            !names(&mcp, SECRET),
            "software_catalog.index over MCP names a V3 service while mcp-client is cleared for V2 ({input}): {mcp}"
        );
        if input["q"].is_null() {
            assert!(
                names(&mcp, OPEN),
                "the V2 service stays listed over MCP ({input}): {mcp}"
            );
            assert!(names(&rest, OPEN), "{input}: {rest}");
        }
    }
}

/// The metrics list over MCP leaves out the V3 service and names the V2
/// one. Zone N admits no V3, so there REST does not list it either; in
/// zone V3 REST lists it and MCP must not. The MCP side is meaningful only
/// in zone V3 (#848).
#[laravel::test]
async fn the_metrics_list_over_mcp_leaves_out_a_service_above_the_door(app: Application) {
    let org = org().await;
    let (status, rest) = doors::rest(&app, &org.first, command("metrics_reports.index"), &json!({})).await;
    assert_eq!(status, 200, "{rest}");
    assert!(names(&rest, OPEN), "{rest}");
    assert_eq!(
        names(&rest, SECRET),
        cfg!(feature = "zone-v3"),
        "REST lists V3 exactly where the zone admits it: {rest}"
    );
    let (status, mcp) = doors::tool(&app, &org.first, command("metrics_reports.index"), &json!({})).await;
    assert_eq!(status, 200, "the list still answers over MCP: {mcp}");
    assert!(names(&mcp, OPEN), "the V2 service stays listed over MCP: {mcp}");
    assert!(
        !names(&mcp, SECRET),
        "metrics_reports.index over MCP names a V3 service while mcp-client is cleared for V2: {mcp}"
    );
}

/// The filter follows the live data class, never a stored or cached one:
/// once a person lowers the service to V2 (through
/// `software_catalog.meta.update`, so every `DataClassListener` runs), the
/// door cleared for V2 lists it. Clearing the door itself for V3 is
/// refused in zone N (`422`), so the raise of the clearance is not tested
/// here.
#[laravel::test]
async fn a_service_lowered_to_the_door_returns_to_the_mcp_list(app: Application) {
    let org = org().await;
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(
        !names(&mcp, SECRET),
        "software_catalog.index over MCP names a V3 service while mcp-client is cleared for V2: {mcp}"
    );

    let mut input = json!({ "kind": "system", "namespace": "default", "name": SECRET });
    input["values"] = values(&org, "V2");
    let (status, body) = class_change(&app, &org, &input).await;
    assert_eq!(status, 200, "lowered to V2: {body}");
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(
        names(&mcp, SECRET),
        "a V2 service is listed over a door cleared for V2: {mcp}"
    );
}

/// The input for a generic call of `command`: the V3 service in the path
/// parameters `kind`, `namespace` and `name`, `1` in any other.
fn generic_input(command: &Command) -> Value {
    let input: Map<String, Value> = ulb_core::registry::path_params(command.path)
        .into_iter()
        .map(|param| {
            let value = match param {
                "kind" => json!("system"),
                "namespace" => json!("default"),
                "name" => json!(SECRET),
                _ => json!(1),
            };
            (param.to_owned(), value)
        })
        .collect();
    Value::Object(input)
}

/// The input for a generic call of `command` with the V3 service's name in
/// every text property its input schema declares (such as `q`), on top of
/// the path parameters of [`generic_input`]; `None` for a command without
/// a text property.
fn secret_in_text(command: &Command) -> Option<Value> {
    let schema = (command.input_schema)();
    let properties = schema.get("properties")?.as_object()?;
    let mut input = generic_input(command);
    let mut any = false;
    for (name, property) in properties {
        if property.get("type").and_then(Value::as_str) == Some("string") {
            input[name.as_str()] = json!(SECRET);
            any = true;
        }
    }
    any.then_some(input)
}

/// Generic over every reading command (`GET`) of every bundle: an
/// administrator, who reads everything, asks each one over MCP with an
/// empty input, with the V3 service in its path parameters, and with the
/// V3 service's name in every text property of its input schema (such as
/// `q`, so a search or a filter by name is covered). The catalog is the
/// wider one of [`wider`]: a second source that conflicts on the V3
/// service, a kept V2 component of the V3 system and a link of the V3
/// service. No successful answer names the V3 service while the door is
/// cleared for V2: a new list (or any answer) that carries service entries
/// without the door's filter fails here. Commands that answer an error for
/// these inputs (`4xx`) are not covered by this test.
#[laravel::test]
async fn no_mcp_answer_names_a_service_above_the_door(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{rest}");
    assert!(names(&rest, SECRET), "the setup holds the V3 service: {rest}");

    let mut answered = Vec::new();
    let mut leaking = Vec::new();
    for command in app::registry::commands()
        .into_iter()
        .filter(|c| c.method == Method::Get)
    {
        let mut inputs = vec![json!({})];
        let in_path = generic_input(command);
        if in_path.as_object().is_some_and(|input| !input.is_empty()) {
            inputs.push(in_path);
        }
        inputs.extend(secret_in_text(command));
        for input in inputs {
            let (status, body) = doors::tool(&app, &org.first, command, &input).await;
            if !(200..300).contains(&status) {
                continue;
            }
            answered.push(command.name);
            if names(&body, SECRET) {
                leaking.push(format!("{} {input}", command.name));
            }
        }
    }
    for list in [
        "software_catalog.index",
        "metrics_reports.index",
        "search.index",
        "data_access.links.index",
    ] {
        assert!(answered.contains(&list), "`{list}` answers over MCP: {answered:?}");
    }
    assert!(
        leaking.is_empty(),
        "MCP answers that name the V3 service while mcp-client is cleared for V2: {leaking:?}"
    );
}

/// Each list of services declares a `ServiceList`, so the MCP door knows
/// which entries to filter; each declaration names a `GET` command.
#[test]
fn the_lists_of_services_declare_a_service_list() {
    let lists: Vec<&str> = service_lists().into_iter().map(|list| list.command).collect();
    for name in ["software_catalog.index", "metrics_reports.index"] {
        assert!(lists.contains(&name), "`{name}` declares no ServiceList: {lists:?}");
    }
    for name in &lists {
        let command = app::registry::command(name).unwrap_or_else(|| panic!("ServiceList names no command `{name}`"));
        assert_eq!(command.method, Method::Get, "`{name}` is a list, a read");
    }
}

/// The catalog's `total` counts the whole catalog, not the entries a filter
/// shows: over MCP it loses every service above the door, also one that the
/// filter left out, so the number cannot tell that a hidden service exists.
#[laravel::test]
async fn the_catalog_total_over_mcp_counts_only_what_the_door_carries(app: Application) {
    let org = org().await;
    for input in [json!({}), json!({ "q": OPEN }), json!({ "q": SECRET })] {
        let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &input).await;
        assert_eq!(status, 200, "{input}: {rest}");
        let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &input).await;
        assert_eq!(status, 200, "{input}: {mcp}");
        assert_eq!(rest["total"], 2, "REST counts both ({input})");
        assert_eq!(mcp["total"], 1, "MCP counts only the V2 service ({input})");
    }
}

/// The V2 component kept in the catalog that names the V3 system as its
/// system (`spec.system`), so its `part_of` is the V3 service.
const PART: &str = "offen-teil-q7k2";
const PART_REF: &str = "component:default/offen-teil-q7k2";
/// A V3 component, the only entity with these facet values.
const SECRET_PART_REF: &str = "component:default/geheim-v3-q7k2-dienst";
const SECRET_TYPE: &str = "geheimart-q7k2";
const SECRET_LIFECYCLE: &str = "geheimphase-q7k2";
const SECRET_OWNER: &str = "group:default/geheimgruppe-q7k2";
/// An entity whose code class is V3: zone N does not admit it, so REST
/// neither lists nor counts it there.
const HIDDEN_REF: &str = "system:default/verborgen-q7k2";

const WIDER: &str = "apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: offen-teil-q7k2
spec:
  type: website
  lifecycle: production
  owner: team
  system: geheim-v3-q7k2
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: geheim-v3-q7k2-dienst
spec:
  type: geheimart-q7k2
  lifecycle: geheimphase-q7k2
  owner: geheimgruppe-q7k2
  system: geheim-v3-q7k2
---
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: verborgen-q7k2
spec:
  owner: team
";

/// A second source that declares the V3 system as well; the first source
/// holds it, so this one records the conflict (Backstage's rule).
const CONFLICTING: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: geheim-v3-q7k2
spec:
  owner: team
";

async fn store_meta(reference: &str, values: &Value) {
    meta::store(reference, values.as_object().expect("object"))
        .await
        .expect("meta");
}

/// Widens the catalog of [`org`]: the entities of [`WIDER`] with their
/// classes, a second source with a conflict on the V3 system (stored as a
/// sync stores it), and a link of the V3 service to the connection kind
/// `mcp-client`, made while it was V2 and kept (suspended) after it was
/// raised to V3 again through `software_catalog.meta.update` (so every
/// `DataClassListener` runs), as links are never deleted.
async fn wider(app: &Application, org: &Org) {
    let entities = ulb_bundle_software_catalog::read_file(WIDER).expect("catalog").entities;
    let stored = store_source("demo:mcp-lists-wider", &entities).await.expect("catalog");
    assert_eq!(stored.stored.len(), 3, "{stored:?}");
    store_meta(PART_REF, &values(org, "V2")).await;
    store_meta(SECRET_PART_REF, &values(org, "V3")).await;
    let mut hidden = values(org, "V3");
    hidden["confidentiality_code"] = json!("V3");
    store_meta(HIDDEN_REF, &hidden).await;

    let entities = ulb_bundle_software_catalog::read_file(CONFLICTING)
        .expect("catalog")
        .entities;
    let stored = store_source("gitlab:4711", &entities).await.expect("catalog");
    assert_eq!(stored.conflicts, vec![SECRET_REF.to_owned()], "{stored:?}");
    put_source(&SourceRow {
        source: "gitlab:4711",
        project: Some(4711),
        unit: Some(org.team.id),
        path: "ulb/it/zweite-quelle",
        web_url: None,
        state: READ,
        blob: None,
        problem: None,
        refused: &[],
        conflicts: &stored.conflicts,
    })
    .await
    .expect("source");

    store_meta(SECRET_REF, &values(org, "V2")).await;
    let link = json!({ "kind": connections::MCP_KIND, "service": SECRET_REF });
    let (status, body) = doors::rest(app, &org.first, command("data_access.links.store"), &link).await;
    assert!(matches!(status, 200 | 201), "linked while V2: {body}");
    let mut raise = json!({ "kind": "system", "namespace": "default", "name": SECRET });
    raise["values"] = values(org, "V3");
    let (status, body) = class_change(app, org, &raise).await;
    assert_eq!(status, 200, "raised to V3 again, the link suspended: {body}");
}

/// A change of the extra information that moves a class from or to V3:
/// the first administrator asks, the second approves (CLS-01.7); the
/// approval's answer.
async fn class_change(app: &Application, org: &Org, input: &Value) -> (u16, Value) {
    let (status, body) = doors::rest(app, &org.first, command("software_catalog.meta.update"), input).await;
    assert_eq!(status, 200, "{body}");
    assert!(
        !body["meta"]["pending"].is_null(),
        "a class change from or to V3 waits: {body}"
    );
    let mut entity = input.clone();
    if let Some(entity) = entity.as_object_mut() {
        entity.remove("values");
    }
    doors::rest(app, &org.second, command("software_catalog.meta.approve"), &entity).await
}

/// The catalog list names its sources with something to say, such as a
/// reference another source held first. A conflict on the V3 service names
/// it, so over MCP no source names it (REST does).
#[laravel::test]
async fn the_catalog_sources_over_mcp_name_no_conflict_on_a_service_above_the_door(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{rest}");
    assert!(
        names(&rest["sources"], SECRET_REF),
        "REST names the conflict on the V3 service: {rest}"
    );
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(
        !names(&mcp["sources"], SECRET),
        "the sources of software_catalog.index over MCP name a V3 service: {}",
        mcp["sources"]
    );
    assert!(
        !names(&mcp, SECRET),
        "software_catalog.index over MCP names a V3 service while mcp-client is cleared for V2: {mcp}"
    );
}

/// A V2 component whose system is the V3 service stays listed over MCP,
/// but no field of the answer names the V3 system (its `part_of` and the
/// `part_of` facet); its own page over MCP names it neither (relations,
/// `part_of`). REST names the system in both.
#[laravel::test]
async fn a_v2_part_of_a_v3_system_is_listed_over_mcp_without_naming_it(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let input = json!({ "kind": "component" });
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &input).await;
    assert_eq!(status, 200, "{rest}");
    let listed = |body: &Value| {
        body["entities"]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["ref"] == PART_REF))
            .cloned()
    };
    let entry = listed(&rest).expect("REST lists the V2 component");
    assert_eq!(entry["part_of"], SECRET_REF, "REST names its system: {entry}");

    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &input).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(listed(&mcp).is_some(), "the V2 component stays listed over MCP: {mcp}");
    let mut leaks = Vec::new();
    if names(&mcp, SECRET) {
        leaks.push(format!("software_catalog.index: {mcp}"));
    }

    let at = json!({ "kind": "component", "namespace": "default", "name": PART });
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.show"), &at).await;
    assert_eq!(status, 200, "{rest}");
    assert!(names(&rest, SECRET_REF), "REST shows the relation: {rest}");
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.show"), &at).await;
    assert_eq!(status, 200, "the page of a V2 service answers over MCP: {mcp}");
    if names(&mcp, SECRET) {
        leaks.push(format!("software_catalog.show: {mcp}"));
    }
    assert!(
        leaks.is_empty(),
        "over MCP the V2 component names its V3 system: {leaks:#?}"
    );
}

/// The facets are made over the whole catalog: over MCP they offer no
/// value that only a held service brings (its type, lifecycle, owner),
/// while REST offers them.
#[laravel::test]
async fn the_catalog_facets_over_mcp_offer_nothing_only_a_held_service_brings(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{rest}");
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{mcp}");
    for (facet, value) in [
        ("types", SECRET_TYPE),
        ("lifecycles", SECRET_LIFECYCLE),
        ("owners", SECRET_OWNER),
    ] {
        assert!(
            names(&rest["facets"][facet], value),
            "REST offers `{value}` in `{facet}`: {}",
            rest["facets"]
        );
        assert!(
            !names(&mcp["facets"][facet], value),
            "the facet `{facet}` over MCP offers `{value}`, which only a V3 service brings: {}",
            mcp["facets"]
        );
    }
    assert!(names(&mcp["facets"]["types"], "website"), "{}", mcp["facets"]);
}

/// The total over MCP is REST's total less the held services that REST
/// counts: an entity the zone does not admit (code class V3 in zone N) is
/// counted by neither, so it is not taken off again.
#[laravel::test]
async fn the_catalog_total_over_mcp_loses_only_held_services_rest_counts(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let (status, all) = doors::rest(&app, &org.first, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{all}");
    let held = [SECRET_REF, SECRET_PART_REF, HIDDEN_REF];
    let entries = all["entities"].as_array().expect("entities");
    assert_eq!(
        all["total"],
        entries.len(),
        "an unfiltered list counts what it lists: {all}"
    );
    assert_eq!(
        entries.iter().any(|entry| entry["ref"] == HIDDEN_REF),
        cfg!(feature = "zone-v3"),
        "REST lists an entry of code class V3 exactly where the zone admits it: {all}"
    );
    let carried = entries
        .iter()
        .filter(|entry| !held.iter().any(|reference| entry["ref"] == *reference))
        .count();
    for input in [json!({}), json!({ "q": SECRET }), json!({ "kind": "component" })] {
        let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.index"), &input).await;
        assert_eq!(status, 200, "{input}: {rest}");
        assert_eq!(
            rest["total"], all["total"],
            "the total counts the whole catalog ({input})"
        );
        let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.index"), &input).await;
        assert_eq!(status, 200, "{input}: {mcp}");
        assert_eq!(
            mcp["total"], carried,
            "MCP counts what REST counts less the held services REST counts ({input}): REST {}",
            rest["total"]
        );
    }
}

/// The search finds catalog entities by name; over MCP it finds no service
/// above the door (no title, no link), REST finds it.
#[laravel::test]
async fn the_search_over_mcp_finds_no_service_above_the_door(app: Application) {
    let org = org().await;
    let input = json!({ "q": SECRET });
    let (status, rest) = doors::rest(&app, &org.first, command("search.index"), &input).await;
    assert_eq!(status, 200, "{rest}");
    assert!(names(&rest, SECRET), "REST finds the V3 service: {rest}");
    let (status, mcp) = doors::tool(&app, &org.first, command("search.index"), &input).await;
    assert_eq!(status, 200, "the search still answers over MCP: {mcp}");
    assert!(
        !names(&mcp, SECRET),
        "search.index over MCP finds a V3 service while mcp-client is cleared for V2: {mcp}"
    );
    let (status, mcp) = doors::tool(&app, &org.first, command("search.index"), &json!({ "q": OPEN })).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(names(&mcp, OPEN), "the V2 service is found over MCP: {mcp}");
}

/// A link of a service to a connection kind stays when its class rises
/// above the kind's clearance (suspended, never deleted), so a V3 service
/// can have a link in zone N. The list of links over MCP leaves it out;
/// REST lists it.
#[laravel::test]
async fn a_link_of_a_service_above_the_door_is_not_listed_over_mcp(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let (status, rest) = doors::rest(&app, &org.first, command("data_access.links.index"), &json!({})).await;
    assert_eq!(status, 200, "{rest}");
    assert!(
        names(&rest, SECRET_REF),
        "REST lists the link of the V3 service: {rest}"
    );
    let (status, mcp) = doors::tool(&app, &org.first, command("data_access.links.index"), &json!({})).await;
    assert_eq!(status, 200, "the list still answers over MCP: {mcp}");
    assert!(
        !names(&mcp, SECRET),
        "data_access.links.index over MCP names a V3 service while mcp-client is cleared for V2: {mcp}"
    );
}

/// The edit of a V2 component whose system is the V3 service answers its
/// page: REST names the system, MCP (the write itself is allowed, the
/// component is V2) names it neither as a field, a relation nor in the file.
#[laravel::test]
async fn an_edit_over_mcp_names_no_service_above_the_door(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let mut edit = json!({ "kind": "component", "namespace": "default", "name": PART });
    edit["values"] = values(&org, "V2");
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.meta.update"), &edit).await;
    assert_eq!(status, 200, "{rest}");
    assert!(names(&rest, SECRET), "REST answers the page with its system: {rest}");
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.meta.update"), &edit).await;
    assert_eq!(status, 200, "the edit of a V2 service is carried over MCP: {mcp}");
    assert_eq!(mcp["ref"], PART_REF, "{mcp}");
    assert!(
        !names(&mcp, SECRET),
        "software_catalog.meta.update over MCP names a V3 service while mcp-client is cleared for V2: {mcp}"
    );
}

/// The file of a page fails closed over MCP: `null` for the V2 component
/// that names the V3 system (REST has the file), present for a service that
/// names no held service.
#[laravel::test]
async fn the_file_of_a_page_over_mcp_is_null_only_when_it_named_a_held_service(app: Application) {
    let org = org().await;
    wider(&app, &org).await;
    let part = json!({ "kind": "component", "namespace": "default", "name": PART });
    let (status, rest) = doors::rest(&app, &org.first, command("software_catalog.show"), &part).await;
    assert_eq!(status, 200, "{rest}");
    assert!(rest["yaml"].is_string(), "REST shows the file: {rest}");
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.show"), &part).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(mcp["yaml"].is_null(), "the file names the V3 system: {mcp}");

    let open = json!({ "kind": "system", "namespace": "default", "name": OPEN });
    let (status, mcp) = doors::tool(&app, &org.first, command("software_catalog.show"), &open).await;
    assert_eq!(status, 200, "{mcp}");
    assert!(
        mcp["yaml"].is_string(),
        "a page that names no held service keeps its file: {mcp}"
    );
}
