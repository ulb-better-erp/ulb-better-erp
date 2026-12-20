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

/// `values` with the KPI class the data class gives it (CLS-01.2).
fn with_kpi(mut values: Value) -> Value {
    values["confidentiality_kpi"] = values["confidentiality_data"].clone();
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
    /// A second holder of the lead's keys on Web: approves class changes
    /// from or to V3 (CLS-01.7).
    second: User,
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
    let second = join(&web).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, second.id, web.id)
        .await
        .expect("role");
    Org {
        second,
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

/// A REST update that moves a class from or to V3 waits for a second
/// person (CLS-01.7): the second lead approves it; the approval's answer.
async fn update_approved(app: &Application, org: &Org, values: Value) -> (u16, Value) {
    let (status, body) = update(app, &org.lead, values, false).await;
    assert_eq!(status, 200, "{body}");
    assert!(body["meta"]["pending"].is_object(), "waits for a second person: {body}");
    doors::rest(app, &org.second, command("software_catalog.meta.approve"), &at(PORTAL)).await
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
            "confidentiality_kpi",
            "confidentiality_docs",
            "owning_unit",
            "stakeholders"
        ]
    );
    assert_eq!(
        body["meta"]["values"],
        with_kpi(classes("V2", "V2", "V2", json!({}))),
        "defaults shown"
    );
    assert_eq!(body["meta"]["may_edit"], false);
    let (status, body) = show(&app, &org.lead).await;
    assert_eq!(
        (status, body["meta"]["may_edit"].clone()),
        (200, json!(true)),
        "the team's lead"
    );

    let (status, body) = update_approved(
        &app,
        &org,
        classes("V3", "V1", "V2", json!({ "owning_unit": org.web.id })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["meta"]["values"],
        with_kpi(classes("V3", "V1", "V2", json!({ "owning_unit": org.web.id }))),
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
    let (status, body) = update_approved(&app, &org, classes("V3", "V2", "V3", json!({}))).await;
    assert_eq!(status, 200, "V3 data and docs leave the entry shown: {body}");
    assert_eq!(body["has_docs"], false, "the portal has no docs annotation");
    let (status, body) = update_approved(&app, &org, json!({ "confidentiality_code": "V3" })).await;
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
        Value::Object(
            ulb_bundle_software_catalog::meta::check(&definition, &converted).expect("passes the definition")
        ),
        with_kpi(Value::Object(converted)),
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
    // REST: the MCP door writes no V3 class (the_mcp_door_writes_no_class_above_its_clearance).
    let (status, _) = update_approved(&app, &org, classes("V1", "V3", "V2", json!({}))).await;
    assert_eq!(status, 200);
    assert_eq!(
        heard(PORTAL),
        ["V2->V1"],
        "a change of another class is no data class change"
    );
}

#[path = "../database/migrations/2026_12_20_100000_add_catalog_kpi_class.rs"]
mod kpi_class;

/// The four class groups in the order of the definition (CLS-01).
const GROUPS: [&str; 4] = [
    "confidentiality_data",
    "confidentiality_code",
    "confidentiality_kpi",
    "confidentiality_docs",
];

/// The keys of the confidentiality fields of the bundled definition.
fn class_keys() -> Vec<String> {
    app::bundles::software_catalog::meta::definition()
        .expect("definition")
        .fields
        .into_iter()
        .filter(|field| {
            matches!(
                field.kind,
                ulb_bundle_software_catalog::meta::FieldType::Confidentiality { .. }
            )
        })
        .map(|field| field.key)
        .collect()
}

/// CLS-01.1: an editor sets the KPI class V1 to V3 (V1 and V2 on REST and
/// MCP, V3 on REST: the MCP door writes no class above its clearance); V4
/// is refused; without a value the KPI class is the data class.
#[laravel::test]
async fn an_editor_sets_the_kpi_class_and_v4_is_refused_req_cls_01_1_e684(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    // V1 and V2 on both doors; V3 on REST (the MCP door is cleared up to
    // V2 and writes no V3 class, see the test below).
    for (class, mcp) in [("V1", true), ("V2", true), ("V1", false)] {
        let mut values = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
        values["confidentiality_kpi"] = json!(class);
        let (status, body) = update(&app, &org.lead, values, mcp).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["meta"]["values"]["confidentiality_kpi"], class, "stored as given");
        assert_eq!(
            body["meta"]["values"]["confidentiality_data"], "V2",
            "the data class on its own"
        );
    }
    for mcp in [false, true] {
        let mut values = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
        values["confidentiality_kpi"] = json!("V4");
        let (status, body) = update(&app, &org.lead, values, mcp).await;
        if mcp {
            assert_eq!(status, 403, "a V4 value is held before it is checked: {body}");
            assert!(body.to_string().contains("held"), "{body}");
        } else {
            assert_eq!(status, 422, "{body}");
        }
        let stored = app::bundles::software_catalog::meta::values_of(PORTAL)
            .await
            .expect("values");
        assert_eq!(stored["confidentiality_kpi"], "V1", "a refused save changes nothing");
    }
    let mut values = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
    values["confidentiality_kpi"] = json!("V4");
    let (_, body) = update(&app, &org.lead, values, false).await;
    assert!(
        body["message"]
            .to_string()
            .contains("confidentiality_kpi: V4 is never processed"),
        "{body}"
    );
    let mut values = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
    values["confidentiality_kpi"] = json!("V3");
    let (status, body) = update_approved(&app, &org, values).await;
    assert_eq!(
        (status, body["meta"]["values"]["confidentiality_kpi"].clone()),
        (200, json!("V3")),
        "{body}"
    );
    // A save without it takes the data class: V3 here, so not a fixed V2.
    // The data class is stored directly, so no data class change is
    // announced (another test counts the announcements of the portal).
    let mut stored = app::bundles::software_catalog::meta::values_of(PORTAL)
        .await
        .expect("values");
    stored.insert("confidentiality_data".to_owned(), json!("V3"));
    stored.insert("confidentiality_kpi".to_owned(), json!("V1"));
    app::bundles::software_catalog::meta::store(PORTAL, &stored)
        .await
        .expect("store");
    // KPI V1 -> V3 waits for the second lead (CLS-01.7).
    let (status, body) = update_approved(
        &app,
        &org,
        classes("V3", "V1", "V1", json!({ "owning_unit": org.web.id })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["meta"]["values"]["confidentiality_kpi"], "V3",
        "a save without it takes the data class"
    );
}

/// A door that is not cleared for a class may neither write it nor change
/// a service that holds it: else an MCP client cleared up to V2 could
/// lower a V3 KPI class and then read the metrics (CLS-01.1, #369).
#[laravel::test]
async fn the_mcp_door_writes_no_class_above_its_clearance(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let mut values = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
    values["confidentiality_kpi"] = json!("V3");
    let (status, body) = update(&app, &org.lead, values.clone(), true).await;
    assert_eq!(status, 403, "{body}");
    assert!(body.to_string().contains("held"), "{body}");
    let (status, body) = update_approved(&app, &org, values).await;
    assert_eq!(status, 200, "REST is no connection: {body}");
    let mut lower = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
    lower["confidentiality_kpi"] = json!("V1");
    let (status, body) = update(&app, &org.lead, lower, true).await;
    assert_eq!(status, 403, "lowering a V3 class over MCP: {body}");
    let stored = app::bundles::software_catalog::meta::values_of(PORTAL)
        .await
        .expect("values");
    assert_eq!(stored["confidentiality_kpi"], "V3", "nothing changed");
}

/// CLS-01.2: values stored before the KPI class read their data class as
/// KPI class, on every door, and the migration stores it so.
#[laravel::test]
async fn a_service_saved_before_reads_its_data_class_as_kpi_class_req_cls_01_2_d32d(app: Application) {
    use app::bundles::software_catalog::meta;
    let org = org().await;
    portal(&org.web).await;
    let before = classes("V3", "V1", "V2", json!({ "owning_unit": org.web.id }));
    meta::store(PORTAL, before.as_object().expect("map"))
        .await
        .expect("store");
    // REST: the MCP door holds a V3 data class.
    let (status, body) = doors::rest(&app, &org.member, command("software_catalog.show"), &at(PORTAL)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["meta"]["values"]["confidentiality_kpi"], "V3",
        "read before the migration"
    );
    assert_eq!(
        meta::class_for(
            &meta::values_of(PORTAL).await.expect("values"),
            ulb_bundle_software_catalog::meta::Governs::Kpi
        ),
        ulb_core::InformationClass::V3
    );
    meta::store(
        "component:default/ohne",
        &json!({ "owning_unit": 7 }).as_object().cloned().expect("map"),
    )
    .await
    .expect("store");
    laravel::db::transaction(async |tx| kpi_class::migrate(tx).await)
        .await
        .expect("migrate");
    assert_eq!(
        Value::Object(meta::values_of(PORTAL).await.expect("values")),
        with_kpi(before),
        "the migration copies the data class"
    );
    assert_eq!(
        Value::Object(meta::values_of("component:default/ohne").await.expect("values")),
        json!({ "owning_unit": 7 }),
        "without a data class nothing is added"
    );
    let mut set = meta::values_of(PORTAL).await.expect("values");
    set.insert("confidentiality_kpi".to_owned(), json!("V1"));
    meta::store(PORTAL, &set).await.expect("store");
    laravel::db::transaction(async |tx| kpi_class::migrate(tx).await)
        .await
        .expect("migrate");
    assert_eq!(
        meta::values_of(PORTAL).await.expect("values")["confidentiality_kpi"],
        "V1",
        "a set value stays"
    );
}

/// CLS-01.5: the service page shows the four class groups side by side,
/// each with its label and value.
#[laravel::test]
async fn the_service_page_shows_the_four_class_groups_req_cls_01_5_7772(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let mut values = classes("V2", "V1", "V3", json!({ "owning_unit": org.web.id }));
    values["confidentiality_kpi"] = json!("V1");
    let (status, body) = update_approved(&app, &org, values).await;
    assert_eq!(status, 200, "{body}");
    let response = app
        .get("/catalog/component/default/portal")
        .acting_as(&org.member)
        .await;
    let page = response.assert_ok().assert_inertia();
    let entity = page.prop("entity").expect("entity").clone();
    let shown: Vec<(String, String, String)> = entity["meta"]["definition"]["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .filter(|field| field["type"] == "confidentiality")
        .map(|field| {
            let key = field["key"].as_str().expect("key").to_owned();
            let value = entity["meta"]["values"][&key].as_str().expect("value").to_owned();
            (key, field["label"].as_str().expect("label").to_owned(), value)
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("confidentiality_data", "Vertraulichkeitsklasse der Daten", "V2"),
            ("confidentiality_code", "Vertraulichkeitsklasse des Softwarecodes", "V1"),
            ("confidentiality_kpi", "Vertraulichkeitsklasse der Kennzahlen", "V1"),
            ("confidentiality_docs", "Vertraulichkeitsklasse der Dokumentation", "V3"),
        ]
        .map(|(key, label, value)| (key.to_owned(), label.to_owned(), value.to_owned()))
    );
}

/// CLS-01.6: the catalog list shows the four class groups of each entry.
#[laravel::test]
async fn the_catalog_list_shows_the_four_class_groups_req_cls_01_6_a6d7(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let mut values = classes("V2", "V1", "V1", json!({ "owning_unit": org.web.id }));
    values["confidentiality_kpi"] = json!("V3");
    let (status, body) = update_approved(&app, &org, values).await;
    assert_eq!(status, 200, "{body}");
    let response = app.get("/catalog").acting_as(&org.member).await;
    let page = response.assert_ok().assert_inertia();
    let listing = page.prop("listing").expect("listing").clone();
    let entry = &listing["entities"][0];
    assert_eq!(entry["ref"], PORTAL, "{listing}");
    assert_eq!(
        entry["classes"],
        json!([
            { "key": "confidentiality_data", "label": "Vertraulichkeitsklasse der Daten", "class": "V2" },
            { "key": "confidentiality_code", "label": "Vertraulichkeitsklasse des Softwarecodes", "class": "V1" },
            { "key": "confidentiality_kpi", "label": "Vertraulichkeitsklasse der Kennzahlen", "class": "V3" },
            { "key": "confidentiality_docs", "label": "Vertraulichkeitsklasse der Dokumentation", "class": "V1" },
        ])
    );
    let (status, listed) = doors::rest(&app, &org.member, command("software_catalog.index"), &json!({})).await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(
        listed["entities"][0]["classes"], entry["classes"],
        "the list command alike"
    );
}

/// CLS-01.8: class groups are data of the definition: every class field it
/// holds appears in the form's definition, on REST and MCP, on the page
/// and in the list, none named in code.
#[laravel::test]
async fn every_class_field_of_the_definition_appears_on_every_door_req_cls_01_8_f897(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let keys = class_keys();
    assert_eq!(keys, GROUPS, "the bundled groups");
    let (status, body) = show(&app, &org.lead).await;
    assert_eq!(status, 200, "{body}");
    let in_form: Vec<String> = body["meta"]["definition"]["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .filter(|field| field["type"] == "confidentiality")
        .filter_map(|field| field["key"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(in_form, keys, "REST and MCP (show compares both)");
    for key in &keys {
        assert!(body["meta"]["values"][key].is_string(), "{key} has a value");
    }
    let response = app.get("/catalog/component/default/portal").acting_as(&org.lead).await;
    let page = response.assert_ok().assert_inertia();
    let entity = page.prop("entity").expect("entity").clone();
    assert_eq!(entity["meta"], body["meta"], "the page shows what the doors answer");
    let response = app.get("/catalog").acting_as(&org.lead).await;
    let page = response.assert_ok().assert_inertia();
    let listed: Vec<String> = page.prop("listing").expect("listing")["entities"][0]["classes"]
        .as_array()
        .expect("classes")
        .iter()
        .filter_map(|class| class["key"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(listed, keys, "the list");
}

/// An empty class value over MCP is classed as the default it becomes, not
/// as text: a V2 door cannot reach a V3 default by sending "" (CLS-01).
#[laravel::test]
async fn an_empty_class_value_is_classed_as_its_default(_app: Application) {
    use app::bundles::software_catalog::data_class::highest_class;
    use ulb_core::InformationClass;
    let given = json!({ "confidentiality_data": "", "confidentiality_kpi": null, "confidentiality_code": "V1" });
    assert_eq!(
        highest_class(PORTAL, given.as_object()).await.expect("class"),
        InformationClass::V2,
        "the defaults (V2), nothing stored"
    );
    let raised = json!({ "confidentiality_code": "V3" });
    assert_eq!(
        highest_class(PORTAL, raised.as_object()).await.expect("class"),
        InformationClass::V3
    );
}

/// CLS-01.7: a change of a class group from or to V3 applies only after a
/// second holder of the key approves it; until then the old value applies.
/// Who asked cannot approve, nor can anyone without the key; other edits
/// wait; below V3 the editor's key is enough.
#[laravel::test]
async fn a_class_change_from_or_to_v3_waits_for_a_second_person_req_cls_01_7_0df6(app: Application) {
    use app::bundles::software_catalog::meta;
    let org = org().await;
    portal(&org.web).await;
    let portal_at = at(PORTAL);
    let approve =
        async |user: &User| doors::rest(&app, user, command("software_catalog.meta.approve"), &portal_at).await;
    let at_v2 = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
    let (status, body) = update(&app, &org.lead, at_v2.clone(), false).await;
    assert_eq!(
        (status, body["meta"]["pending"].clone()),
        (200, Value::Null),
        "below V3: applies at once {body}"
    );

    let mut raised = at_v2.clone();
    raised["confidentiality_kpi"] = json!("V3");
    let (status, body) = update(&app, &org.lead, raised.clone(), false).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["meta"]["pending"],
        json!({ "requested_by": org.lead.name, "own": true, "may_approve": false, "changes": [
            { "key": "confidentiality_kpi", "label": "Vertraulichkeitsklasse der Kennzahlen", "before": "V2", "after": "V3" }
        ] })
    );
    assert_eq!(
        body["meta"]["values"]["confidentiality_kpi"], "V2",
        "the old value applies"
    );
    assert_eq!(
        meta::values_of(PORTAL).await.expect("values")["confidentiality_kpi"],
        "V2"
    );
    let (status, seen) = show(&app, &org.second).await;
    assert_eq!(
        (status, seen["meta"]["pending"]["may_approve"].clone()),
        (200, json!(true))
    );
    assert_eq!(
        show(&app, &org.member).await.1["meta"]["pending"],
        Value::Null,
        "only who may edit sees it"
    );

    let (status, body) = update(&app, &org.second, at_v2.clone(), false).await;
    assert_eq!(status, 409, "other edits wait: {body}");
    let (status, body) = approve(&org.lead).await;
    assert_eq!(status, 403, "not who asked: {body}");
    let (status, _) = approve(&org.member).await;
    assert_eq!(status, 403, "not without the key");
    let (status, body) = approve(&org.second).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["meta"]["values"]["confidentiality_kpi"], "V3", "applies now");
    assert_eq!(body["meta"]["pending"], Value::Null);
    assert_eq!(approve(&org.second).await.0, 404, "approved once");

    // Down from V3 waits too; withdrawn, nothing changes.
    let (status, body) = update(&app, &org.lead, at_v2.clone(), false).await;
    assert_eq!(
        (status, body["meta"]["values"]["confidentiality_kpi"].clone()),
        (200, json!("V3"))
    );
    assert_eq!(
        doors::rest(
            &app,
            &org.member,
            command("software_catalog.meta.withdraw"),
            &at(PORTAL)
        )
        .await
        .0,
        403,
        "not without the key"
    );
    let (status, body) = doors::rest(
        &app,
        &org.second,
        command("software_catalog.meta.withdraw"),
        &at(PORTAL),
    )
    .await;
    assert_eq!(
        (status, body["meta"]["pending"].clone()),
        (200, Value::Null),
        "rejected by the second"
    );
    assert_eq!(
        meta::values_of(PORTAL).await.expect("values")["confidentiality_kpi"],
        "V3"
    );
    assert_eq!(
        doors::rest(
            &app,
            &org.member,
            command("software_catalog.meta.withdraw"),
            &at(PORTAL)
        )
        .await
        .0,
        403
    );
}

/// Two approvals at once apply a waiting class change once (CLS-01.7).
#[laravel::test]
async fn two_approvals_at_once_apply_a_class_change_once(app: Application) {
    let org = org().await;
    portal(&org.web).await;
    let third = join(&org.web).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, third.id, org.web.id)
        .await
        .expect("role");
    let (status, body) = update(
        &app,
        &org.lead,
        classes("V3", "V1", "V2", json!({ "owning_unit": org.web.id })),
        false,
    )
    .await;
    assert!(status == 200 && body["meta"]["pending"].is_object(), "{body}");
    let approve = command("software_catalog.meta.approve");
    let portal_at = at(PORTAL);
    let (first, second) = tokio::join!(
        doors::rest(&app, &org.second, approve, &portal_at),
        doors::rest(&app, &third, approve, &portal_at),
    );
    let mut statuses = [first.0, second.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 404], "{first:?} {second:?}");
}

/// CLS-01.7: a request holds only the classes. The other fields of the same
/// save apply at once; the approver sees and applies exactly the waiting
/// classes over what is stored then; and approving over MCP is cleared for
/// the classes it would set, so a door cleared up to V2 cannot approve V3.
#[laravel::test]
async fn only_the_classes_wait_and_an_approval_is_cleared_for_them(app: Application) {
    use app::bundles::software_catalog::meta;
    let org = org().await;
    portal(&org.web).await;
    let mut values = classes("V2", "V1", "V2", json!({ "owning_unit": org.web.id }));
    values["confidentiality_kpi"] = json!("V3");
    values["stakeholders"] = json!([{ "unit": org.data.id, "role": "Betrieb" }]);
    let (status, body) = update(&app, &org.lead, values, false).await;
    assert_eq!(status, 200, "{body}");
    let stored = meta::values_of(PORTAL).await.expect("values");
    assert_eq!(
        stored["stakeholders"],
        json!([{ "unit": org.data.id, "role": "Betrieb" }]),
        "applies at once"
    );
    assert_eq!(
        meta::class_for(&stored, ulb_bundle_software_catalog::meta::Governs::Kpi),
        ulb_core::InformationClass::V2,
        "the class waits"
    );
    let changes = show(&app, &org.second).await.1["meta"]["pending"]["changes"].clone();
    let keys: Vec<&str> = changes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|change| change["key"].as_str())
        .collect();
    assert_eq!(
        keys,
        ["confidentiality_code", "confidentiality_kpi"],
        "the classes of the save wait together, nothing else"
    );

    let (status, body) = doors::tool(&app, &org.second, command("software_catalog.meta.approve"), &at(PORTAL)).await;
    assert_eq!(status, 403, "the MCP door is cleared up to V2: {body}");
    assert!(body.to_string().contains("held"), "{body}");
    assert_eq!(
        meta::class_for(
            &meta::values_of(PORTAL).await.expect("values"),
            ulb_bundle_software_catalog::meta::Governs::Kpi
        ),
        ulb_core::InformationClass::V2
    );

    let (status, body) = doors::rest(&app, &org.second, command("software_catalog.meta.approve"), &at(PORTAL)).await;
    assert_eq!(status, 200, "{body}");
    let stored = meta::values_of(PORTAL).await.expect("values");
    assert_eq!(stored["confidentiality_kpi"], "V3");
    assert_eq!(
        stored["stakeholders"],
        json!([{ "unit": org.data.id, "role": "Betrieb" }]),
        "kept"
    );
}
