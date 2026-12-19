//! Bundle `software-catalog`, slice #338 (CAT-04): extra information on
//! catalog entities from the definition `catalog-entity-meta`: three
//! confidentiality classes, for data, software code and documentation (V4
//! refused; V3 code hides the entry in zone N), owning team, stakeholders
//! (named only to who sees them, RCH-02), on REST and MCP alike.

mod doors;

use app::bundles::software_catalog::store_source;
use app::bundles::software_catalog::sync::{READ, SourceRow, put_source};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_software_catalog::read_file;

const PORTAL: &str = "component:default/portal";

/// The confidentiality classes of data, code and docs, and `rest`.
fn classes(data: &str, code: &str, docs: &str, rest: Value) -> Value {
    let mut values = rest;
    values["confidentiality_data"] = json!(data);
    values["confidentiality_code"] = json!(code);
    values["confidentiality_docs"] = json!(docs);
    values
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

async fn kind(key: &str) -> OrgUnitKind {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: false
    })
    .await
    .expect("kind")
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .expect("unit")
}

async fn join(unit: &OrgUnit) -> User {
    let user = User::factory().create().await.expect("account");
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .expect("member");
    user
}

/// Department with teams Web and Daten; the lead of Web holds every key
/// that is not root-only (so `software_catalog.manage`) on Web.
struct Org {
    department: OrgUnit,
    web: OrgUnit,
    data: OrgUnit,
    lead: User,
    member: User,
    above: User,
}

async fn org() -> Org {
    let root = unit(None, &kind("directorate").await, "Organisation").await;
    let department = unit(Some(&root), &kind("department").await, "IT").await;
    let team = kind("team").await;
    let web = unit(Some(&department), &team, "Web").await;
    let data = unit(Some(&department), &team, "Daten").await;
    let lead = join(&web).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, web.id)
        .await
        .expect("role");
    Org {
        member: join(&web).await,
        above: join(&department).await,
        lead,
        department,
        web,
        data,
    }
}

/// The portal, read from the GitLab project of team `team`.
async fn portal(team: &OrgUnit) {
    let text = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: portal\n  title: Webportal\n\
                spec:\n  type: website\n  lifecycle: production\n  owner: web\n";
    let entities = read_file(text).expect("reads").entities;
    store_source("gitlab:101", &entities).await.expect("store");
    put_source(&SourceRow {
        source: "gitlab:101",
        project: Some(101),
        unit: Some(team.id),
        path: "ulb/it/web/portal",
        web_url: Some("https://git.example.test/ulb/it/web/portal"),
        state: READ,
        blob: None,
        problem: None,
        refused: &[],
        conflicts: &[],
    })
    .await
    .expect("source");
}

fn at(reference: &str) -> Value {
    let (kind, rest) = reference.split_once(':').expect("ref");
    let (namespace, name) = rest.split_once('/').expect("ref");
    json!({ "kind": kind, "namespace": namespace, "name": name })
}

async fn show(app: &Application, user: &User) -> (u16, Value) {
    let rest = doors::rest(app, user, command("software_catalog.show"), &at(PORTAL)).await;
    let mcp = doors::tool(app, user, command("software_catalog.show"), &at(PORTAL)).await;
    assert_eq!(rest.0, mcp.0, "REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "REST and MCP alike");
    }
    rest
}

async fn update(app: &Application, user: &User, values: Value, mcp: bool) -> (u16, Value) {
    let mut input = at(PORTAL);
    input["values"] = values;
    let command = command("software_catalog.meta.update");
    if mcp {
        doors::tool(app, user, command, &input).await
    } else {
        doors::rest(app, user, command, &input).await
    }
}

#[laravel::test]
async fn the_fields_come_from_the_definition_req_cat_04_1_c47e(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let (status, body) = show(&app, &org.member).await;
    assert_eq!(status, 200, "{body}");
    let keys: Vec<&str> = body["meta"]["definition"]["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|field| field["key"].as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "confidentiality_data",
            "confidentiality_code",
            "confidentiality_docs",
            "owning_unit",
            "stakeholders"
        ]
    );
    assert_eq!(
        body["meta"]["values"],
        classes("V2", "V2", "V2", json!({})),
        "defaults shown"
    );
    assert_eq!(body["meta"]["may_edit"], false);
    let (status, body) = show(&app, &org.lead).await;
    assert_eq!(
        (status, body["meta"]["may_edit"].clone()),
        (200, json!(true)),
        "the team's lead"
    );

    let (status, body) = update(
        &app,
        &org.lead,
        classes("V3", "V1", "V2", json!({ "owning_unit": org.web.id })),
        true,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["meta"]["values"],
        classes("V3", "V1", "V2", json!({ "owning_unit": org.web.id })),
        "each class kept on its own; a V3 data class leaves the entry shown"
    );
    assert_eq!(body["meta"]["units"][org.web.id.to_string()], "Web");
    let (status, body) = update(&app, &org.lead, json!({ "farbe": "rot" }), false).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("farbe: is no field of the definition"))
    );
}

#[laravel::test]
async fn v4_is_refused_and_v3_code_is_hidden_in_zone_n(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    for field in ["confidentiality_data", "confidentiality_code", "confidentiality_docs"] {
        let (status, body) = update(&app, &org.lead, json!({ field: "V4" }), false).await;
        assert_eq!(
            (status, body["message"].as_str().map(str::to_owned)),
            (422, Some(format!("{field}: V4 is never processed by the platform")))
        );
    }
    let (status, body) = update(&app, &org.lead, classes("V3", "V2", "V3", json!({})), false).await;
    assert_eq!(status, 200, "V3 data and docs leave the entry shown: {body}");
    assert_eq!(body["has_docs"], false, "the portal has no docs annotation");
    let (status, body) = update(&app, &org.lead, json!({ "confidentiality_code": "V3" }), false).await;
    assert_eq!(
        (status, body),
        (
            200,
            json!({ "ref": PORTAL, "hidden": true,
                    "reason": "zone N does not admit the entry's confidentiality class V3: the entity is no longer shown here" })
        ),
        "stored, and no longer shown in zone N"
    );
    for user in [&org.member, &org.lead] {
        assert_eq!(show(&app, user).await.0, 404);
        let list = doors::rest(&app, user, command("software_catalog.index"), &json!({}))
            .await
            .1;
        assert_eq!(list["total"], 0, "hidden from the list");
    }
    app.get("/catalog/component/default/portal")
        .acting_as(&org.member)
        .await
        .assert_status(404);
}

#[laravel::test]
async fn editing_needs_the_key_on_the_owning_team(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    assert_eq!(update(&app, &org.member, json!({}), false).await.0, 403);
    assert_eq!(update(&app, &org.above, json!({}), true).await.0, 403);
    let (status, body) = update(&app, &org.lead, json!({ "owning_unit": org.data.id }), false).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (403, Some("needs software_catalog.manage on the new owning team"))
    );
    let (status, body) = update(&app, &org.lead, json!({ "owning_unit": 999_999 }), false).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("owning_unit: no organisation unit 999999"))
    );
    let head = join(&org.department).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, head.id, org.department.id)
        .await
        .expect("role");
    assert_eq!(
        update(&app, &head, json!({ "owning_unit": org.data.id }), false)
            .await
            .0,
        200
    );
    assert_eq!(
        update(&app, &org.lead, json!({ "owning_unit": org.web.id }), false)
            .await
            .0,
        403,
        "the key on the owning team decides now"
    );
}

#[laravel::test]
async fn a_owning_team_other_than_the_files_team_is_a_problem(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let head = join(&org.department).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, head.id, org.department.id)
        .await
        .expect("role");
    let (_, body) = update(&app, &head, json!({ "owning_unit": org.web.id }), false).await;
    assert_eq!(body["meta"]["problems"], json!([]));
    let (_, body) = update(&app, &head, json!({ "owning_unit": org.data.id }), false).await;
    assert_eq!(
        body["meta"]["problems"],
        json!(["the owning team Daten is not Web, the team whose GitLab project holds the file"])
    );
    assert_eq!(
        body["meta"]["values"]["owning_unit"], org.data.id,
        "shown, not corrected"
    );
}

fn names(body: &Value) -> Vec<Value> {
    body["meta"]["stakeholders"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            json!([
                entry["party"]["kind"],
                entry["party"]["id"],
                entry["party"]["name"],
                entry["role"]
            ])
        })
        .collect()
}

/// The stakeholder entries without the units: a unit id may equal an
/// account id by chance, it is a different table.
fn persons_only(body: &Value) -> Value {
    body["meta"]["stakeholders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["party"]["kind"] != "unit")
        .cloned()
        .collect()
}

/// Whether a JSON value holds `number` as a number or as a whole string.
/// A substring search found id 5 inside id 15 and failed at random.
fn carries_number(value: &Value, number: u64) -> bool {
    match value {
        Value::Number(n) => n.as_u64() == Some(number),
        Value::String(s) => s.trim() == number.to_string(),
        Value::Array(items) => items.iter().any(|v| carries_number(v, number)),
        Value::Object(map) => map.values().any(|v| carries_number(v, number)),
        _ => false,
    }
}

#[laravel::test]
async fn stakeholders_are_named_only_to_who_sees_them(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let (status, body) = update(
        &app,
        &org.lead,
        json!({ "stakeholders": [
            { "person": org.member.id, "role": "Fachverantwortung" },
            { "unit": org.data.id, "role": "Betrieb" },
        ] }),
        false,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let named = json!(["person", org.member.id, org.member.name, "Fachverantwortung"]);
    let unit = json!(["unit", org.data.id, "Daten", "Betrieb"]);
    for viewer in [&org.member, &org.lead] {
        assert_eq!(names(&show(&app, viewer).await.1), [named.clone(), unit.clone()]);
    }
    let hidden = json!(["person", null, null, "Fachverantwortung"]);
    let (status, body) = show(&app, &org.above).await;
    assert_eq!(status, 200);
    assert_eq!(
        names(&body),
        [hidden, unit.clone()],
        "RCH-02: the level above sees no persons below"
    );
    assert!(!body.to_string().contains(&org.member.name), "the name appears nowhere");
    assert!(
        !carries_number(&persons_only(&body), org.member.id),
        "nor the account id"
    );
}

#[laravel::test]
async fn an_edit_keeps_the_persons_the_editor_does_not_see(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    // The head of the department holds only the catalog key: no
    // `org.people.view`, so the persons of Web stay hidden (RCH-02).
    let head = join(&org.department).await;
    app::roles::give_root_role(
        "Katalogpflege",
        |entry| entry.key == "software_catalog.manage",
        head.id,
        org.department.id,
    )
    .await
    .expect("role");
    update(
        &app,
        &org.lead,
        json!({ "stakeholders": [{ "person": org.member.id, "role": "Fachverantwortung" }] }),
        false,
    )
    .await;
    let (status, body) = update(
        &app,
        &head,
        json!({ "stakeholders": [{ "unit": org.web.id, "role": "Betrieb" }] }),
        false,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, body) = show(&app, &org.lead).await;
    assert_eq!(
        names(&body),
        [
            json!(["unit", org.web.id, "Web", "Betrieb"]),
            json!(["person", org.member.id, org.member.name, "Fachverantwortung"]),
        ]
    );
    let (status, body) = update(
        &app,
        &org.lead,
        json!({ "stakeholders": [{ "person": 999_999, "role": "x" }] }),
        false,
    )
    .await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("stakeholders: names no known person or unit"))
    );
}

#[laravel::test]
async fn the_page_offers_the_form_only_to_who_may_edit(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let response = app.get("/catalog/component/default/portal").acting_as(&org.lead).await;
    let page = response.assert_ok().assert_inertia();
    let choices = page.prop("choices").cloned().unwrap_or_default();
    let units: Vec<&str> = choices["units"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|unit| unit["name"].as_str())
        .collect();
    assert_eq!(units, ["Daten", "IT", "Organisation", "Web"]);
    let persons: Vec<u64> = choices["persons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|person| person["id"].as_u64())
        .collect();
    assert!(persons.contains(&org.member.id), "the lead sees their team");
    assert!(!persons.contains(&org.above.id), "not the level above");
    app.get("/catalog/component/default/portal")
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("choices", Value::Null);
}

#[path = "../database/migrations/2026_12_13_180000_split_catalog_confidentiality_classes.rs"]
mod split_classes;

/// Values stored before the split (one `information_class`) become the
/// three confidentiality classes, so every zone shows what it showed; the
/// result passes the current definition.
#[laravel::test]
async fn a_stored_information_class_becomes_three_confidentiality_classes_req_cat_04_2_e7e0(_app: Application) {
    use app::bundles::software_catalog::meta;
    let legacy = |value: Value| value.as_object().cloned().expect("map");
    meta::store(
        "component:default/alt",
        &legacy(json!({ "information_class": "V3", "owning_unit": 7 })),
    )
    .await
    .expect("store");
    meta::store("component:default/ohne", &legacy(json!({ "owning_unit": 7 })))
        .await
        .expect("store");
    laravel::db::transaction(async |tx| split_classes::migrate(tx).await)
        .await
        .expect("migrate");
    let converted = meta::values_of("component:default/alt").await.expect("values");
    assert_eq!(
        Value::Object(converted.clone()),
        classes("V3", "V3", "V3", json!({ "owning_unit": 7 }))
    );
    assert!(
        !meta::admitted(Some(&converted)) && !meta::docs_admitted(&converted),
        "V3 stays hidden in zone N"
    );
    let definition = meta::definition().expect("definition");
    assert_eq!(
        ulb_bundle_software_catalog::meta::check(&definition, &converted).expect("passes the definition"),
        converted
    );
    assert_eq!(
        Value::Object(meta::values_of("component:default/ohne").await.expect("values")),
        json!({ "owning_unit": 7 }),
        "without a class nothing is added"
    );
}

/// What the listener below heard (#368): data class changes of services.
static HEARD: std::sync::Mutex<Vec<(String, String, String)>> = std::sync::Mutex::new(Vec::new());

fn hear(
    changed: app::bundles::software_catalog::data_class::DataClassChanged,
) -> app::bundles::software_catalog::data_class::ListenerFuture {
    Box::pin(async move {
        HEARD.lock().expect("lock").push((
            changed.reference,
            changed.before.label().to_owned(),
            changed.after.label().to_owned(),
        ));
        Ok(())
    })
}

inventory::submit! {
    app::bundles::software_catalog::data_class::DataClassListener { key: "test.hear", on_change: hear }
}

#[laravel::test]
async fn the_data_class_governs_data_and_a_change_is_announced_req_cat_04_2_e7e0(app: Application) {
    use app::bundles::software_catalog::data_class::data_class;
    use ulb_core::InformationClass;

    assert_eq!(
        data_class("component:default/unknown").await.expect("class"),
        InformationClass::V2,
        "a service without an entry counts as V2"
    );
    let org = org().await;
    portal(&org.web).await;
    assert_eq!(
        data_class(PORTAL).await.expect("class"),
        InformationClass::V2,
        "no value: V2"
    );
    let heard = |reference: &str| {
        HEARD
            .lock()
            .expect("lock")
            .iter()
            .filter(|(heard, _, _)| heard == reference)
            .map(|(_, before, after)| format!("{before}->{after}"))
            .collect::<Vec<_>>()
    };
    let (status, body) = update(&app, &org.lead, classes("V1", "V2", "V2", json!({})), false).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(data_class(PORTAL).await.expect("class"), InformationClass::V1);
    assert_eq!(heard(PORTAL), ["V2->V1"]);
    let (status, _) = update(&app, &org.lead, classes("V1", "V3", "V2", json!({})), true).await;
    assert_eq!(status, 200);
    assert_eq!(
        heard(PORTAL),
        ["V2->V1"],
        "a change of another class is no data class change"
    );
}
