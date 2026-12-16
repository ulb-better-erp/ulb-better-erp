//! Bundle `service-catalog`, slices #92 and #91 (SVC-02 to SVC-04, SVC-06,
//! SVC-08 to SVC-10): service drafts in the core data set 2.4, the register
//! and its API on REST and MCP alike; who reads which visibility; an edit
//! never empties a field a passed decision point needed; a ready draft
//! passes its decision point by approvals of someone who did not write it.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_service_catalog::data_set::{bundled, missing};
use ulb_bundle_service_catalog::phase::Phase;

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

async fn kind(key: &str, isolated: bool, owns_services: bool) -> OrgUnitKind {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: owns_services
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

/// The library with a department and teams Ausleihe and Daten; an isolated
/// institute with its own team. The lead of Ausleihe holds every key that is
/// not root-only (so `service_catalog.manage`) on Ausleihe.
struct Org {
    department: OrgUnit,
    lending: OrgUnit,
    lead: User,
    /// Holds Leitung on the department above Ausleihe.
    head: User,
    member: User,
    above: User,
    other_team: User,
    institute: User,
    outsider: User,
}

async fn org() -> Org {
    let root = unit(None, &kind("directorate", false, false).await, "ULB").await;
    let department = unit(Some(&root), &kind("department", false, false).await, "IT").await;
    let team = kind("team", false, true).await;
    let lending = unit(Some(&department), &team, "Ausleihe").await;
    let data = unit(Some(&department), &team, "Daten").await;
    let institute = unit(Some(&root), &kind("institute", true, false).await, "Institut").await;
    let institute_team = unit(Some(&institute), &team, "Team I").await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .expect("role");
    let head = join(&department).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, head.id, department.id)
        .await
        .expect("role");
    Org {
        head,
        member: join(&lending).await,
        above: join(&department).await,
        other_team: join(&data).await,
        institute: join(&institute_team).await,
        outsider: User::factory().create().await.expect("account"),
        lead,
        department,
        lending,
    }
}

/// `name` on both doors: same status, and the same body on success.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "{name}: REST and MCP alike");
    }
    rest
}

async fn draft(app: &Application, org: &Org, values: Value) -> u64 {
    let input = json!({ "owner_unit_id": org.lending.id, "values": values });
    let (status, body) = doors::rest(app, &org.lead, command("service_catalog.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().expect("id")
}

fn named(name: &str) -> Value {
    json!({ "name": name, "shortDescription": format!("{name} in einem Satz.") })
}

// req: SVC-02.3, SVC-06.2, SVC-09.1
#[laravel::test]
async fn a_draft_feeds_the_register_and_the_api_sends_the_data_sets_labels(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, named("Fernleihe")).await;
    let (status, body) = both(&app, &org.member, "service_catalog.show", &json!({ "service": id })).await;
    assert_eq!(status, 200, "{body}");
    let record = body["record"].as_object().expect("record");
    let labels: Vec<&str> = record.keys().map(String::as_str).collect();
    assert_eq!(labels, bundled().unwrap().keys());
    assert_eq!(record["id"], json!(format!("SV-{id}")));
    assert_eq!(record["realizationStatus"], json!("In Vorbereitung"));
    assert_eq!(record["visibilityLevel"], json!("privat"), "the default");
    assert_eq!(record["provider"], json!("ULB"));
    assert_eq!(
        (body["phase"].clone(), body["next_point"].clone()),
        (json!("idea"), json!(1))
    );
    let gaps: Vec<&str> = body["missing"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|gap| gap["key"].as_str())
        .collect();
    assert_eq!(
        gaps,
        ["mediumDescription", "targetGroups"],
        "what decision point 1 still needs"
    );
    assert_eq!(body["may_edit"], json!(false));
    let (status, body) = both(&app, &org.member, "service_catalog.index", &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(body["services"][0]["service_id"], json!(format!("SV-{id}")));
    assert_eq!(body["services"][0]["owner_unit"], json!("Ausleihe"));
    let (status, body) = both(&app, &org.lead, "service_catalog.fields", &json!({})).await;
    assert_eq!((status, body["version"].clone()), (200, json!("2.4")));
}

// req: SVC-02.2
#[laravel::test]
async fn only_a_manager_of_a_service_owning_unit_creates_and_edits(app: Application) {
    let org = org().await;
    let store = command("service_catalog.store");
    let cases = [
        (
            &org.member,
            org.lending.id,
            named("A"),
            403,
            "needs service_catalog.manage on the unit",
        ),
        (
            &org.lead,
            org.department.id,
            named("A"),
            403,
            "needs service_catalog.manage on the unit",
        ),
        (
            &org.lead,
            org.lending.id,
            json!({ "name": "A" }),
            422,
            "a new draft needs shortDescription (Servicebeschreibung (kurz))",
        ),
        (
            &org.lead,
            org.lending.id,
            json!({ "name": "A", "shortDescription": "B", "farbe": 1 }),
            422,
            "farbe: is no field of the core data set",
        ),
        (
            &org.lead,
            org.lending.id,
            json!({ "name": "A", "shortDescription": "B", "id": "SV-9" }),
            422,
            "id: is set by the platform",
        ),
    ];
    for (user, unit, values, status, message) in cases {
        let input = json!({ "owner_unit_id": unit, "values": values });
        for (got, body) in [
            doors::rest(&app, user, store, &input).await,
            doors::tool(&app, user, store, &input).await,
        ] {
            assert_eq!(
                (got, body["message"].as_str().unwrap_or_default()),
                (status, message),
                "{input}"
            );
        }
    }
    let unknown = json!({ "owner_unit_id": 999_999, "values": named("A") });
    assert_eq!(doors::rest(&app, &org.lead, store, &unknown).await.0, 404);
    let id = draft(&app, &org, named("Fernleihe")).await;
    let update = command("service_catalog.update");
    let input = json!({ "service": id, "values": { "keywords": ["Fernleihe"] } });
    assert_eq!(doors::rest(&app, &org.member, update, &input).await.0, 403);
    let (status, body) = both(&app, &org.lead, "service_catalog.update", &input).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["record"]["keywords"], json!(["Fernleihe"]));
    assert_eq!(body["record"]["name"], json!("Fernleihe"), "fields not named stay");
}

// req: SVC-10.2
#[laravel::test]
async fn the_catalog_is_read_only_inside_the_library_by_visibility(app: Application) {
    let org = org().await;
    let private = draft(&app, &org, named("Privat")).await;
    let mut local = named("Lokal");
    local["visibilityLevel"] = json!("lokal");
    let local = draft(&app, &org, local).await;
    let show = command("service_catalog.show");
    let readers = [
        (&org.lead, true, true),
        (&org.member, true, true),
        (&org.above, true, true),
        (&org.other_team, true, true),
        (&org.institute, false, true),
        (&org.outsider, false, false),
    ];
    for (user, reads_private, reads_local) in readers {
        for (id, reads) in [(private, reads_private), (local, reads_local)] {
            let (status, body) = doors::rest(&app, user, show, &json!({ "service": id })).await;
            assert_eq!(
                status,
                if reads { 200 } else { 404 },
                "user {} service {id}: {body}",
                user.id
            );
            let page = app
                .get(format!("/services/{id}"))
                .acting_as(user)
                .await
                .status()
                .as_u16();
            assert_eq!(page, status, "page and command alike");
        }
        let (_, body) = doors::rest(&app, user, command("service_catalog.index"), &json!({})).await;
        let listed = body["services"].as_array().map_or(0, Vec::len);
        assert_eq!(
            listed,
            usize::from(reads_private) + usize::from(reads_local),
            "register of user {}",
            user.id
        );
    }
    let missing = doors::rest(&app, &org.member, show, &json!({ "service": 999_999 })).await;
    assert_eq!(missing.0, 404, "missing and hidden answer alike");
}

// req: SVC-01.3
#[laravel::test]
async fn an_edit_never_empties_a_field_a_passed_decision_point_needed(app: Application) {
    let org = org().await;
    let mut values = named("Fernleihe");
    values["mediumDescription"] = json!("Bücher aus anderen Bibliotheken.");
    values["targetGroups"] = json!(["Studierende"]);
    values["provider"] = json!("ULB");
    let id = draft(&app, &org, values).await;
    let key = Phase::Concretise.key();
    laravel::db::query!("UPDATE services SET phase = {key} WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let update = command("service_catalog.update");
    for (field, label) in [
        ("mediumDescription", "Servicebeschreibung (mittel)"),
        ("name", "Bezeichnung"),
    ] {
        let input = json!({ "service": id, "values": { field: null } });
        let (status, body) = doors::rest(&app, &org.lead, update, &input).await;
        let expected = format!("a draft past decision point 1 needs {field} ({label})");
        assert_eq!((status, body["message"].as_str()), (422, Some(expected.as_str())));
    }
    let input = json!({ "service": id, "values": { "features": "Bestellen." } });
    assert_eq!(
        doors::rest(&app, &org.lead, update, &input).await.0,
        200,
        "a field of a later point is free"
    );
    let input = json!({ "service": id, "values": { "features": null } });
    assert_eq!(doors::rest(&app, &org.lead, update, &input).await.0, 200);
}

/// The demo services hold every field the decision points they passed
/// needed: generic over the demo data and the field table.
#[laravel::test]
async fn every_demo_service_holds_what_its_phase_needed(app: Application) {
    let path = std::env::temp_dir().join(format!("ulb-services-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    let file = path.to_string_lossy().into_owned();
    app.command_args(["demo:seed", "--only", "service-catalog", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&path).unwrap();
    let definition = bundled().unwrap();
    let rows = app::bundles::service_catalog::Service::query().get().await.unwrap();
    assert_eq!(rows.len(), 3);
    for row in rows {
        let phase = Phase::parse(&row.phase).expect("known phase");
        let gaps: Vec<&str> = missing(&definition, &row.field_values.0, phase.number() - 1)
            .iter()
            .map(|field| field.key.as_str())
            .collect();
        assert!(
            gaps.is_empty(),
            "service {} in phase {} lacks {gaps:?}",
            row.id,
            row.phase
        );
    }
}

/// Role Leitung approves every service draft's decision points.
async fn decision_rule(org: &Org) -> u64 {
    let leitung = app::roles::Role::first_where(app::roles::Role::name.eq(app::roles::LEAD))
        .await
        .unwrap()
        .expect("Leitung");
    create!(app::bundles::approvals::ApprovalRule {
        role_id: leitung.id,
        artifact_type: Some("SV".to_owned()),
        space_id: None,
        part: "approve",
        created_by: org.head.id
    })
    .await
    .expect("rule")
    .id
}

fn concrete(name: &str) -> Value {
    let mut values = named(name);
    values["mediumDescription"] = json!("Bücher aus anderen Bibliotheken.");
    values["targetGroups"] = json!(["Studierende"]);
    values
}

async fn approvals_of(id: u64) -> usize {
    app::bundles::approvals::Approval::query()
        .filter(app::bundles::approvals::Approval::artifact.eq(format!("SV-{id}")))
        .get()
        .await
        .unwrap()
        .len()
}

// req: SVC-03.2
#[laravel::test]
async fn only_a_filled_draft_is_marked_ready_and_stays_filled(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, named("Fernleihe")).await;
    let service = json!({ "service": id });
    let ready = command("service_catalog.ready");
    let (status, body) = doors::rest(&app, &org.lead, ready, &service).await;
    assert_eq!(
        (status, body["message"].as_str().unwrap_or_default()),
        (
            422,
            "decision point 1 needs mediumDescription (Servicebeschreibung (mittel)), targetGroups (Zielgruppen)"
        )
    );
    let fill = json!({ "service": id, "values": concrete("Fernleihe") });
    assert_eq!(
        doors::rest(&app, &org.lead, command("service_catalog.update"), &fill)
            .await
            .0,
        200
    );
    assert_eq!(
        doors::rest(&app, &org.member, ready, &service).await.0,
        403,
        "needs the key"
    );
    let (status, body) = doors::tool(&app, &org.lead, ready, &service).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (body["step"].clone(), body["step_label"].clone()),
        (json!("ready"), json!("bereit"))
    );
    assert_eq!(
        doors::rest(&app, &org.lead, ready, &service).await.0,
        409,
        "ready already"
    );
    let empty = json!({ "service": id, "values": { "targetGroups": null } });
    let (status, body) = doors::rest(&app, &org.lead, command("service_catalog.update"), &empty).await;
    assert_eq!(
        (status, body["message"].as_str().unwrap_or_default()),
        (
            422,
            "a draft ready for decision point 1 needs targetGroups (Zielgruppen)"
        )
    );
    let rework = command("service_catalog.rework");
    let (status, body) = doors::tool(&app, &org.lead, rework, &service).await;
    assert_eq!((status, body["step"].clone()), (200, json!("working")), "{body}");
    assert_eq!(
        doors::rest(&app, &org.lead, rework, &service).await.0,
        409,
        "in work already"
    );
}

// req: SVC-01.4, SVC-04.2
#[laravel::test]
async fn the_last_approval_of_someone_who_did_not_write_it_moves_the_draft_on(app: Application) {
    let org = org().await;
    decision_rule(&org).await;
    let id = draft(&app, &org, concrete("Fernleihe")).await;
    let artifact = json!({ "artifact": format!("SV-{id}") });
    let approve = command("approvals.approve");
    assert_eq!(
        doors::rest(&app, &org.head, approve, &artifact).await.0,
        200,
        "an approval of a draft in work moves nothing"
    );
    let (_, body) = doors::rest(
        &app,
        &org.lead,
        command("service_catalog.show"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(
        (body["phase"].clone(), body["step"].clone()),
        (json!("idea"), json!("working"))
    );
    let service = json!({ "service": id });
    assert_eq!(
        doors::rest(&app, &org.lead, command("service_catalog.ready"), &service)
            .await
            .0,
        200
    );
    assert_eq!(approvals_of(id).await, 0, "marking ready starts the decision afresh");
    let (status, body) = doors::rest(&app, &org.lead, approve, &artifact).await;
    assert_eq!(status, 403, "whoever wrote the draft never approves it: {body}");
    let (status, body) = doors::tool(&app, &org.head, approve, &artifact).await;
    assert_eq!(status, 200, "{body}");
    let (_, body) = doors::rest(&app, &org.lead, command("service_catalog.show"), &service).await;
    assert_eq!(
        (body["phase"].clone(), body["step"].clone(), body["next_point"].clone()),
        (json!("concretise"), json!("working"), json!(2)),
        "{body}"
    );
    assert_eq!(
        approvals_of(id).await,
        0,
        "the next decision point starts with no approvals"
    );
}

// req: SVC-03.3
#[laravel::test]
async fn sending_a_ready_draft_back_withdraws_its_approvals(app: Application) {
    let org = org().await;
    decision_rule(&org).await;
    let second = create!(app::roles::Role {
        org_unit_id: org.department.id,
        name: "Fachprüfung"
    })
    .await
    .expect("role");
    create!(app::bundles::approvals::ApprovalRule {
        role_id: second.id,
        artifact_type: Some("SV".to_owned()),
        space_id: None,
        part: "approve",
        created_by: org.head.id
    })
    .await
    .expect("rule");
    let id = draft(&app, &org, concrete("Fernleihe")).await;
    let service = json!({ "service": id });
    assert_eq!(
        doors::rest(&app, &org.lead, command("service_catalog.ready"), &service)
            .await
            .0,
        200
    );
    let artifact = json!({ "artifact": format!("SV-{id}") });
    assert_eq!(
        doors::rest(&app, &org.head, command("approvals.approve"), &artifact)
            .await
            .0,
        200
    );
    assert_eq!(approvals_of(id).await, 1, "one of two rules approved");
    let (_, body) = doors::rest(&app, &org.lead, command("service_catalog.show"), &service).await;
    assert_eq!(body["step"], json!("ready"), "still waiting for the second rule");
    assert_eq!(
        doors::rest(&app, &org.lead, command("service_catalog.rework"), &service)
            .await
            .0,
        200
    );
    assert_eq!(approvals_of(id).await, 0);
}

fn indicators() -> Value {
    json!([
        { "key": "availability", "label": "Verfügbarkeit", "value": 99.1, "unit": "%", "target": 99.5 },
        { "key": "open_incidents", "label": "Offene Störungen", "value": 1, "target": 2, "direction": "lower" }
    ])
}

// req: SVC-11.2
#[laravel::test]
async fn only_holders_of_the_health_key_see_and_record_the_health_metrics(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, named("Fernleihe")).await;
    let keeper = join(&org.lending).await;
    app::roles::give_root_role(
        "Pflege",
        |entry| entry.key == "service_catalog.manage",
        keeper.id,
        org.lending.id,
    )
    .await
    .expect("role");
    let record = json!({ "service": id, "indicators": indicators() });
    let put = command("service_catalog.health.record");
    for user in [&org.member, &keeper] {
        let (status, body) = doors::rest(&app, user, put, &record).await;
        assert_eq!(
            (status, body["message"].as_str().unwrap_or_default()),
            (
                403,
                "needs service_catalog.manage and service_catalog.health on the unit"
            )
        );
    }
    let (status, body) = doors::tool(&app, &org.lead, put, &record).await;
    assert_eq!(status, 200, "{body}");
    let ratings: Vec<&Value> = body["indicators"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["rating"])
        .collect();
    assert_eq!(ratings, [&json!("off_target"), &json!("on_target")]);
    let bad = json!({ "service": id, "indicators": [{ "key": "a", "label": "A" }] });
    let (status, body) = doors::rest(&app, &org.lead, put, &bad).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("indicator 1: value must be a finite number"))
    );
    let service = json!({ "service": id });
    let show = command("service_catalog.health.show");
    let readers = [
        (&org.lead, 200),
        (&org.head, 200),
        (&org.member, 403),
        (&keeper, 403),
        (&org.above, 403),
        (&org.other_team, 403),
        (&org.institute, 404),
        (&org.outsider, 404),
    ];
    for (user, expected) in readers {
        let (status, body) = both(&app, user, "service_catalog.health.show", &service).await;
        assert_eq!(status, expected, "user {}: {body}", user.id);
        let (_, detail) = doors::rest(&app, user, command("service_catalog.show"), &service).await;
        if expected != 404 {
            assert_eq!(detail["may_see_health"], json!(expected == 200), "user {}", user.id);
        }
    }
    let (_, body) = doors::rest(&app, &org.head, show, &service).await;
    assert_eq!(body["indicators"][0]["rating_label"], json!("außerhalb des Ziels"));
    let cleared = json!({ "service": id, "indicators": [] });
    assert_eq!(doors::rest(&app, &org.lead, put, &cleared).await.0, 200);
    let (_, body) = doors::rest(&app, &org.lead, show, &service).await;
    assert_eq!(body["indicators"], json!([]), "the whole set is replaced");
}

/// No read of the catalog other than `service_catalog.health.show` carries
/// a health metric, not even for a holder of the key: register, record,
/// page and search (generic over the GET commands of the bundle).
// req: SVC-11.3
#[laravel::test]
async fn health_metrics_appear_only_when_asked_for(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, named("Fernleihe")).await;
    let record = json!({ "service": id, "indicators": indicators() });
    assert_eq!(
        doors::rest(&app, &org.lead, command("service_catalog.health.record"), &record)
            .await
            .0,
        200
    );
    let reads = app::registry::commands()
        .into_iter()
        .filter(|c| c.bundle == "service-catalog" && c.method == app::registry::Method::Get)
        .filter(|c| c.name != "service_catalog.health.show");
    let mut checked = 0;
    for read in reads {
        let input = if read.path.contains("{service}") {
            json!({ "service": id })
        } else {
            json!({})
        };
        let (status, body) = doors::rest(&app, &org.lead, read, &input).await;
        assert_eq!(status, 200, "{}: {body}", read.name);
        assert!(
            !body.to_string().contains("Verfügbarkeit"),
            "{} carries a health metric",
            read.name
        );
        checked += 1;
    }
    assert!(checked >= 3, "register, record and field table");
    for path in [
        format!("/services/{id}"),
        "/services".to_owned(),
        "/api/search?q=Verf%C3%BCgbarkeit".to_owned(),
    ] {
        let page = app.get(&path).acting_as(&org.lead).await;
        assert!(!page.text().contains("Verfügbarkeit"), "{path} carries a health metric");
    }
}
