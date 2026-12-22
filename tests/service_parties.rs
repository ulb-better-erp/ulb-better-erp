//! The persons of a service draft and the phase groups (SLC-09.1, SLC-09.2,
//! SLC-09.13, #709): a new draft has a product owner, its creator unless
//! the editor names another; editors name project lead and the expert
//! group of each decision point, only persons they see; the register and
//! the draft show the handbook's group of the phase.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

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
    .unwrap()
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .unwrap()
}

async fn join(unit: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

/// Team Ausleihe with its lead (who manages its drafts) and a member; an
/// isolated institute whose member nobody in the library sees.
struct Org {
    lending: OrgUnit,
    lead: User,
    member: User,
    colleague: User,
    institute: User,
}

async fn org() -> Org {
    let root = unit(None, &kind("directorate", false, false).await, "ULB").await;
    let team = kind("team", false, true).await;
    let lending = unit(Some(&root), &team, "Ausleihe").await;
    let institute = unit(Some(&root), &kind("institute", true, false).await, "Institut").await;
    let institute_team = unit(Some(&institute), &team, "Team I").await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    Org {
        member: join(&lending).await,
        colleague: join(&lending).await,
        institute: join(&institute_team).await,
        lead,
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

async fn draft(app: &Application, org: &Org, extra: Value) -> (u16, Value) {
    let mut input = json!({
        "owner_unit_id": org.lending.id,
        "values": { "name": "Scan-Service", "shortDescription": "Scans auf Bestellung." },
    });
    input
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    doors::rest(app, &org.lead, command("service_catalog.store"), &input).await
}

/// `(user, role, point)` of each party a viewer sees.
fn parties(body: &Value) -> Vec<(u64, String, Option<u64>)> {
    body["parties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|party| {
            (
                party["user_id"].as_u64().unwrap(),
                party["role"].as_str().unwrap().to_owned(),
                party["point"].as_u64(),
            )
        })
        .collect()
}

#[laravel::test]
async fn a_new_draft_has_a_product_owner_its_creator_unless_named_req_slc_09_1_8f01(app: Application) {
    let org = org().await;
    let (status, body) = draft(&app, &org, json!({})).await;
    assert_eq!(status, 201, "{body}");
    let own = json!({ "service": body["id"] });
    let (status, shown) = both(&app, &org.member, "service_catalog.parties", &own).await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(parties(&shown), [(org.lead.id, "product_owner".to_owned(), None)]);
    assert_eq!(shown["parties"][0]["label"], "Product Owner");
    assert_eq!(shown["may_edit"], false, "a member reads, the lead edits");
    assert!(shown["choices"].as_array().unwrap().is_empty());

    let (status, body) = draft(&app, &org, json!({ "product_owner": org.member.id })).await;
    assert_eq!(status, 201, "{body}");
    let named = json!({ "service": body["id"] });
    let (_, shown) = both(&app, &org.lead, "service_catalog.parties", &named).await;
    assert_eq!(parties(&shown), [(org.member.id, "product_owner".to_owned(), None)]);
    assert_eq!(shown["may_edit"], true);

    for nobody in [org.institute.id, 999_999] {
        let (status, body) = draft(&app, &org, json!({ "product_owner": nobody })).await;
        assert_eq!(status, 422, "{body}");
        assert_eq!(
            body["message"],
            format!("product_owner: account {nobody} is no person you can name"),
            "an unseen account is refused like an unknown one"
        );
    }

    // The product owner cannot be taken away, only replaced.
    let (status, body) = both(&app, &org.lead, "service_catalog.parties.update", &named).await;
    assert_eq!(status, 422, "{body}");
    assert!(body["message"].as_str().unwrap().contains("product_owner"), "{body}");
    let (_, shown) = both(&app, &org.lead, "service_catalog.parties", &named).await;
    assert_eq!(parties(&shown), [(org.member.id, "product_owner".to_owned(), None)]);
}

#[laravel::test]
async fn editors_name_project_lead_and_experts_per_decision_point_req_slc_09_2_fb65(app: Application) {
    let org = org().await;
    let (_, body) = draft(&app, &org, json!({})).await;
    let id = body["id"].as_u64().unwrap();
    let naming = json!({
        "service": id,
        "product_owner": org.lead.id,
        "project_lead": org.member.id,
        "experts": [
            { "point": 3, "accounts": [org.colleague.id] },
            { "point": 1, "accounts": [org.colleague.id, org.member.id] },
        ],
    });
    let (status, body) = both(&app, &org.member, "service_catalog.parties.update", &naming).await;
    assert_eq!(status, 403, "naming takes service_catalog.manage: {body}");
    let (status, body) = doors::rest(&app, &org.lead, command("service_catalog.parties.update"), &naming).await;
    assert_eq!(status, 200, "{body}");
    let mut expected = vec![
        (org.lead.id, "product_owner".to_owned(), None),
        (org.member.id, "project_lead".to_owned(), None),
        (org.colleague.id, "expert".to_owned(), Some(1)),
        (org.member.id, "expert".to_owned(), Some(1)),
        (org.colleague.id, "expert".to_owned(), Some(3)),
    ];
    expected[2..4].sort_by_key(|party| party.0);
    let mut got = parties(&body);
    got[2..4].sort_by_key(|party| party.0);
    assert_eq!(got, expected, "{body}");
    let labels: Vec<&str> = body["parties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|party| party["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels[4], "Expertengruppe Entscheidungspunkt 3");
    let choices: Vec<u64> = body["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| choice["id"].as_u64().unwrap())
        .collect();
    assert!(
        choices.contains(&org.colleague.id) && !choices.contains(&org.institute.id),
        "{body}"
    );

    for nobody in [org.institute.id, 999_999] {
        let refused = json!({
            "service": id,
            "product_owner": org.lead.id,
            "experts": [{ "point": 2, "accounts": [nobody] }],
        });
        let (status, body) = both(&app, &org.lead, "service_catalog.parties.update", &refused).await;
        assert_eq!(status, 422, "{body}");
        assert_eq!(
            body["message"],
            format!("experts: account {nobody} is no person you can name")
        );
    }
    let twice = json!({
        "service": id,
        "product_owner": org.lead.id,
        "experts": [{ "point": 2, "accounts": [org.member.id] }, { "point": 2, "accounts": [] }],
    });
    let (status, body) = both(&app, &org.lead, "service_catalog.parties.update", &twice).await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["message"], "experts: decision point 2 is named twice");

    // A person the viewer does not see stays out of their list, and naming
    // without the project lead takes the lead off.
    let (status, body) = both(
        &app,
        &org.institute,
        "service_catalog.parties",
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(
        status, 404,
        "a private draft is unknown outside the institution: {body}"
    );
    let without = json!({ "service": id, "product_owner": org.lead.id });
    let (_, body) = both(&app, &org.lead, "service_catalog.parties.update", &without).await;
    assert_eq!(parties(&body), [(org.lead.id, "product_owner".to_owned(), None)]);
    let rows: Option<i64> = laravel::db::query!("SELECT count(*) FROM service_parties WHERE service_id = {id}")
        .scalar()
        .await
        .unwrap();
    assert_eq!(rows, Some(1));
}

#[laravel::test]
async fn the_register_and_the_draft_group_the_phases_as_the_handbook_req_slc_09_13_ac73(app: Application) {
    let org = org().await;
    let (_, body) = draft(&app, &org, json!({})).await;
    assert_eq!(
        (body["segment"].as_str(), body["segment_label"].as_str()),
        (Some("creation"), Some("Service Creation")),
        "{body}"
    );
    let (status, list) = both(&app, &org.member, "service_catalog.index", &json!({})).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["services"][0]["segment_label"], "Service Creation");
    // Every phase falls into its group, as the page shows it.
    for (phase, segment) in [
        ("concretise", "Service Engineering"),
        ("design", "Service Engineering"),
        ("implement", "Service Management"),
        ("operate", "Service Management"),
    ] {
        let id = body["id"].as_u64().unwrap();
        laravel::db::query!("UPDATE services SET phase = {phase} WHERE id = {id}")
            .statement()
            .await
            .unwrap();
        let (_, shown) = both(&app, &org.member, "service_catalog.show", &json!({ "service": id })).await;
        assert_eq!(shown["segment_label"], segment, "{phase}");
    }
}

#[laravel::test]
async fn a_party_is_named_only_to_who_sees_them(app: Application) {
    let org = org().await;
    let (_, body) = draft(&app, &org, json!({})).await;
    let id = body["id"].as_u64().unwrap();
    // Readable library-wide, so the institute member reads it too.
    let open = json!({ "service": id, "values": { "visibilityLevel": "lokal" } });
    let (status, body) = doors::rest(&app, &org.lead, command("service_catalog.update"), &open).await;
    assert_eq!(status, 200, "{body}");
    // Named before by someone who saw them: an institute member as expert.
    let (unseen, now) = (org.institute.id, laravel::now().timestamp());
    laravel::db::query!(
        "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
         VALUES ({id}, {unseen}, 'expert', 2, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    let naming = json!({
        "service": id,
        "product_owner": org.lead.id,
        "experts": [{ "point": 2, "accounts": [org.member.id] }],
    });
    let (status, named) = both(&app, &org.lead, "service_catalog.parties.update", &naming).await;
    assert_eq!(status, 200, "{named}");

    let seen = vec![
        (org.lead.id, "product_owner".to_owned(), None),
        (org.member.id, "expert".to_owned(), Some(2)),
    ];
    for viewer in [&org.member, &org.lead] {
        let (status, shown) = both(&app, viewer, "service_catalog.parties", &json!({ "service": id })).await;
        assert_eq!(status, 200, "{shown}");
        assert_eq!(parties(&shown), seen, "{shown}");
        assert!(!shown.to_string().contains(&org.institute.name), "{shown}");
        let choices: Vec<u64> = shown["choices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|choice| choice["id"].as_u64().unwrap())
            .collect();
        assert!(!choices.contains(&unseen), "{shown}");
    }
    assert_eq!(
        parties(&named),
        seen,
        "the editor's answer leaves them out too: {named}"
    );
    assert!(!named.to_string().contains(&org.institute.name), "{named}");

    // Whoever sees them gets them named: they see themself.
    let (status, own) = both(
        &app,
        &org.institute,
        "service_catalog.parties",
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 200, "{own}");
    assert!(parties(&own).contains(&(unseen, "expert".to_owned(), Some(2))), "{own}");

    // The editor cannot see them, so naming kept them.
    let kept: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM service_parties WHERE service_id = {id} AND user_id = {unseen} AND point = 2"
    )
    .scalar()
    .await
    .unwrap();
    assert_eq!(kept, Some(1));
}

#[laravel::test]
async fn an_unseen_project_lead_stays_until_a_new_one_is_named(app: Application) {
    let org = org().await;
    let (_, body) = draft(&app, &org, json!({})).await;
    let id = body["id"].as_u64().unwrap();
    let (unseen, now) = (org.institute.id, laravel::now().timestamp());
    for (role, point) in [("project_lead", 0), ("product_owner", 0), ("expert", 1)] {
        laravel::db::query!(
            "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
             VALUES ({id}, {unseen}, {role}, {point}, {now}, {now})"
        )
        .statement()
        .await
        .unwrap();
    }
    let stored = async || -> Vec<(String, i32)> {
        laravel::db::query!(
            "SELECT role, point FROM service_parties WHERE service_id = {id} AND user_id = {unseen} ORDER BY role, point"
        )
        .select_as()
        .await
        .unwrap()
    };

    // Named without a lead: the unseen lead and expert stay; a product
    // owner is always named, so the unseen one goes.
    let without = json!({ "service": id, "product_owner": org.lead.id });
    let (status, body) = both(&app, &org.lead, "service_catalog.parties.update", &without).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        stored().await,
        [("expert".to_owned(), 1), ("project_lead".to_owned(), 0)]
    );

    // A new lead replaces the unseen one; the unseen expert stays.
    let with = json!({ "service": id, "product_owner": org.lead.id, "project_lead": org.member.id });
    let (status, body) = both(&app, &org.lead, "service_catalog.parties.update", &with).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(stored().await, [("expert".to_owned(), 1)]);
}
