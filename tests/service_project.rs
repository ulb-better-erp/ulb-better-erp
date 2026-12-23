//! The project of a service draft (SLC-09.5 to SLC-09.8, #709): from phase
//! 2 on a draft links one space; the space page names the draft, the draft
//! page shows how far the space's work items are, and what the next
//! decision point still needs with who delivers it.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::InformationClass;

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

/// Team Ausleihe with its lead and a space; a member of an isolated
/// institute, who sees neither.
struct Org {
    lending: OrgUnit,
    lead: User,
    member: User,
    outsider: User,
    /// The space of Ausleihe.
    space: u64,
    /// The space of Ausleihe Nord, a team below Ausleihe.
    second: u64,
    /// The space of Fernleihe, a team beside Ausleihe.
    foreign: u64,
    /// The space of the isolated institute's team.
    institute: u64,
}

async fn org() -> Org {
    let root = unit(None, &kind("directorate", false, false).await, "ULB").await;
    let team = kind("team", false, true).await;
    let lending = unit(Some(&root), &team, "Ausleihe").await;
    let other = unit(Some(&root), &team, "Fernleihe").await;
    let institute = unit(Some(&root), &kind("institute", true, false).await, "Institut").await;
    let institute_team = unit(Some(&institute), &team, "Team I").await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    let space = app::spaces::create_space(lending.id, "Raum Ausleihe", InformationClass::V2)
        .await
        .unwrap();
    let north = unit(Some(&lending), &team, "Ausleihe Nord").await;
    let second = app::spaces::create_space(north.id, "Raum Nord", InformationClass::V2)
        .await
        .unwrap();
    let foreign = app::spaces::create_space(other.id, "Raum Fernleihe", InformationClass::V2)
        .await
        .unwrap();
    let institute_space = app::spaces::create_space(institute_team.id, "Raum Institut", InformationClass::V2)
        .await
        .unwrap();
    Org {
        member: join(&lending).await,
        outsider: join(&institute_team).await,
        lead,
        lending,
        space: space.id,
        second: second.id,
        foreign: foreign.id,
        institute: institute_space.id,
    }
}

/// A draft of Ausleihe in `phase`, readable in the library (`lokal`).
async fn draft(app: &Application, org: &Org, name: &str, phase: &str) -> u64 {
    let input = json!({
        "owner_unit_id": org.lending.id,
        "values": { "name": name, "shortDescription": "Ein Dienst.", "visibilityLevel": "lokal" },
    });
    let (status, body) = doors::rest(app, &org.lead, command("service_catalog.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_u64().unwrap();
    laravel::db::query!("UPDATE services SET phase = {phase} WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    id
}

async fn link(app: &Application, user: &User, service: u64, space: Option<u64>) -> (u16, Value) {
    let input = json!({ "service": service, "space": space });
    doors::rest(app, user, command("service_catalog.project.set"), &input).await
}

async fn project(app: &Application, user: &User, service: u64) -> Value {
    let (status, body) = doors::rest(
        app,
        user,
        command("service_catalog.project"),
        &json!({ "service": service }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    body
}

/// The space page's notes as `user` sees them.
async fn notes(app: &Application, user: &User, space: u64) -> Value {
    let response = app.get(format!("/spaces/{space}")).acting_as(user).await;
    let page = response.assert_ok().assert_inertia();
    page.prop("notes").cloned().expect("the space page has notes")
}

#[laravel::test]
async fn a_draft_links_one_space_from_phase_two_req_slc_09_5_9792(app: Application) {
    let org = org().await;
    let idea = draft(&app, &org, "Idee", "idea").await;
    let (status, body) = link(&app, &org.lead, idea, Some(org.space)).await;
    assert_eq!(status, 422, "phase 1 links no project: {body}");
    let id = draft(&app, &org, "Konkret", "concretise").await;
    let early = project(&app, &org.lead, idea).await;
    assert_eq!(early["may_link"], false, "an editor links from phase 2 on");
    let before = project(&app, &org.lead, id).await;
    assert_eq!(before["may_link"], true);
    assert_eq!(before["may_unlink"], false, "nothing to unlink yet");
    assert_eq!(
        project(&app, &org.member, id).await["may_link"],
        false,
        "a member is no editor"
    );
    assert_eq!(project(&app, &org.member, id).await["choices"], json!([]));
    assert_eq!(before["linked"], false);
    let offered: Vec<u64> = before["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_u64().unwrap())
        .collect();
    assert!(
        offered.contains(&org.space) && offered.contains(&org.second),
        "{before}"
    );
    assert!(
        !offered.contains(&org.foreign),
        "a space of another team is not offered: {before}"
    );
    let (status, body) = link(&app, &org.lead, id, Some(org.foreign)).await;
    assert_eq!(status, 422, "a space of a team beside the unit: {body}");
    let (status, _) = link(&app, &org.lead, id, Some(org.institute)).await;
    assert_eq!(status, 404, "a space the editor does not see");
    let (status, body) = link(&app, &org.member, id, Some(org.space)).await;
    assert_eq!(status, 403, "only an editor links: {body}");
    let (status, body) = link(&app, &org.lead, id, Some(org.space)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["project"]["space"], "Raum Ausleihe");
    let (status, _) = link(&app, &org.lead, id, Some(org.space)).await;
    assert_eq!(status, 200, "the same space again changes nothing");
    assert_eq!(project(&app, &org.lead, id).await["may_unlink"], true);
    assert_eq!(
        project(&app, &org.member, id).await["may_unlink"],
        false,
        "a member unlinks nothing"
    );
    let (status, body) = link(&app, &org.lead, id, Some(org.second)).await;
    assert_eq!(status, 422, "a second space is refused: {body}");
    let other = draft(&app, &org, "Anderer", "design").await;
    let (status, body) = link(&app, &org.lead, other, Some(org.space)).await;
    assert_eq!(status, 422, "a space carries one draft: {body}");
    let offered = project(&app, &org.lead, other).await;
    assert!(
        !offered["choices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == org.space),
        "a taken space is not offered: {offered}"
    );
    let (status, body) = link(&app, &org.lead, id, None).await;
    assert_eq!(status, 200);
    assert_eq!(body["linked"], false);
    let (status, _) = link(&app, &org.lead, other, Some(org.space)).await;
    assert_eq!(status, 200, "unlinked, the space is free again");
    let (status, _) = link(&app, &org.lead, id, Some(999_999)).await;
    assert_eq!(status, 404, "an unknown space");
    let (status, _) = link(&app, &org.outsider, id, None).await;
    assert_eq!(status, 403, "only an editor unlinks");
    // The catalog is off for a space: it is no project there.
    app::registry::set_switch("service-catalog", org.second, false)
        .await
        .unwrap();
    let (status, _) = link(&app, &org.lead, id, Some(org.second)).await;
    assert_eq!(status, 422, "the catalog is off for the space");
    let offered = project(&app, &org.lead, id).await;
    assert!(
        !offered["choices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == org.second),
        "{offered}"
    );
}

#[laravel::test]
async fn the_space_page_shows_the_drafts_phase_to_its_readers_req_slc_09_6_1fab(app: Application) {
    let org = org().await;
    assert_eq!(notes(&app, &org.lead, org.space).await, json!({}), "no draft yet");
    let id = draft(&app, &org, "Scan-Service", "design").await;
    link(&app, &org.lead, id, Some(org.space)).await;
    let shown = notes(&app, &org.lead, org.space).await;
    assert_eq!(shown["service_draft"]["name"], "Scan-Service");
    assert_eq!(shown["service_draft"]["phase_label"], "Konzipieren");
    assert_eq!(shown["service_draft"]["segment_label"], "Service Engineering");
    // Flagged "möglicherweise V4" (#600), the draft is hidden from whoever
    // does not review flags; the space page names it no more.
    let response = app
        .post("/api/v4-flags")
        .acting_as(&org.lead)
        .header("accept", "application/json")
        .json(json!({ "reference": format!("SV-{id}") }))
        .await;
    assert_eq!(response.status().as_u16(), 201, "{}", response.text());
    let (status, _) = doors::rest(
        &app,
        &org.member,
        command("service_catalog.show"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 404, "the member no longer reads the draft");
    assert_eq!(
        notes(&app, &org.member, org.space).await,
        json!({}),
        "nor sees it on the space page"
    );
}

#[laravel::test]
async fn the_draft_shows_the_spaces_progress_to_who_sees_the_space_req_slc_09_7_3126(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, "Scan-Service", "design").await;
    link(&app, &org.lead, id, Some(org.space)).await;
    let (status, board) = doors::rest(
        &app,
        &org.lead,
        command("board.show"),
        &json!({ "space_id": org.space }),
    )
    .await;
    assert_eq!(status, 200, "{board}");
    // One closed and two open work items of the team; one of another
    // team. The board places a closed item in its done column.
    let (team, other, now) = (org.lending.id, org.lending.id + 1, laravel::now().timestamp());
    for (unit, title, state) in [
        (team, "Scannen", "closed"),
        (team, "Bestellen", "opened"),
        (team, "Liefern", "opened"),
        (other, "Fremd", "closed"),
    ] {
        laravel::db::query!(
            "INSERT INTO work_items (org_unit_id, gitlab_project_id, title, state, sync_state, created_at, updated_at)
             VALUES ({unit}, 1, {title}, {state}, 'pending', {now}, {now})"
        )
        .statement()
        .await
        .unwrap();
    }
    let shown = project(&app, &org.member, id).await;
    assert_eq!(
        shown["project"]["progress"],
        json!({ "done": 1, "total": 3 }),
        "{shown}"
    );
    let (status, by_mcp) = doors::tool(
        &app,
        &org.member,
        command("service_catalog.project"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(by_mcp, shown, "REST and MCP alike");
    let hidden = project(&app, &org.outsider, id).await;
    assert_eq!(
        hidden["project"],
        Value::Null,
        "who does not see the space reads no progress"
    );
    assert_eq!(hidden["linked"], true);
    app::registry::set_switch("board", org.space, false).await.unwrap();
    let off = project(&app, &org.member, id).await;
    assert_eq!(
        off["project"]["progress"],
        Value::Null,
        "the board is off for the space"
    );
}

#[laravel::test]
async fn the_draft_lists_what_its_next_decision_point_needs_and_who_delivers_it_req_slc_09_8_cc80(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, "Scan-Service", "design").await;
    let kinds = |body: &Value| -> Vec<(String, String)> {
        body["needs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|need| need["kind"] != "field")
            .map(|need| {
                (
                    need["kind"].as_str().unwrap().to_owned(),
                    need["role"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let before = project(&app, &org.member, id).await;
    assert_eq!(before["next_point"], 3);
    assert_eq!(
        kinds(&before),
        [
            ("user_stories".to_owned(), "product_owner".to_owned()),
            ("prototype".to_owned(), "project_lead".to_owned())
        ]
    );
    let fields: Vec<&Value> = before["needs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|need| need["kind"] == "field")
        .collect();
    assert!(
        !fields.is_empty(),
        "a draft made in phase 1 lacks fields of point 3: {before}"
    );
    assert!(
        fields
            .iter()
            .all(|need| need["role"] == "product_owner" && need["role_label"] == "Product Owner")
    );
    link(&app, &org.lead, id, Some(org.space)).await;
    let (space, lead, now) = (org.space, org.lead.id, laravel::now().timestamp());
    let requirement: Option<i64> = laravel::db::query!(
        "INSERT INTO requirements (space_id, title, created_by, current_version, created_at, updated_at)
         VALUES ({space}, 'Scannen auf Bestellung', {lead}, 1, {now}, {now}) RETURNING id"
    )
    .scalar()
    .await
    .unwrap();
    assert_eq!(
        kinds(&project(&app, &org.member, id).await),
        [("prototype".to_owned(), "project_lead".to_owned())],
        "a requirement of the space is a user story"
    );
    let requirement = requirement.unwrap();
    laravel::db::query!(
        "INSERT INTO penpot_links (requirement_id, url, file_id, title, created_by, created_at, updated_at)
         VALUES ({requirement}, 'https://penpot.example.org/x', 'abc', 'Entwurf', {lead}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(
        kinds(&project(&app, &org.member, id).await),
        Vec::<(String, String)>::new()
    );
    // Who reads the draft but not the space learns nothing of it.
    let outside = project(&app, &org.outsider, id).await;
    assert_eq!(outside["evidence_hidden"], true);
    assert_eq!(kinds(&outside), Vec::<(String, String)>::new());
    // A bundle that is off for the space counts as missing.
    app::registry::set_switch("penpot-link", space, false).await.unwrap();
    assert_eq!(
        kinds(&project(&app, &org.member, id).await),
        [("prototype".to_owned(), "project_lead".to_owned())]
    );
    app::registry::set_switch("requirements", space, false).await.unwrap();
    assert_eq!(kinds(&project(&app, &org.member, id).await).len(), 2);
    app::registry::set_switch("requirements", space, true).await.unwrap();
    app::registry::set_switch("penpot-link", space, true).await.unwrap();
    assert_eq!(kinds(&project(&app, &org.member, id).await).len(), 0);
    // A requirement flagged "möglicherweise V4" or classed V3 is no user
    // story: not everyone who sees the space reads it.
    laravel::db::query!(
        "INSERT INTO v4_flags (artifact_prefix, artifact_number, state, flagged_by, created_at, updated_at)
         VALUES ('REQ', {requirement}, 'flagged', {lead}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(
        kinds(&project(&app, &org.member, id).await).len(),
        2,
        "flagged, it counts no more"
    );
    laravel::db::query!("DELETE FROM v4_flags WHERE artifact_number = {requirement}")
        .statement()
        .await
        .unwrap();
    laravel::db::query!(
        "INSERT INTO artifact_classes (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at)
         VALUES ('REQ', {requirement}, {space}, 'V3', 'V2', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(
        kinds(&project(&app, &org.member, id).await).len(),
        2,
        "classed V3, it counts no more"
    );
    // Phase 2 needs user stories only; phase 5 needs nothing.
    let early = draft(&app, &org, "Früh", "concretise").await;
    assert_eq!(
        kinds(&project(&app, &org.member, early).await),
        [("user_stories".to_owned(), "product_owner".to_owned())]
    );
    let operated = draft(&app, &org, "Betrieb", "operate").await;
    let done = project(&app, &org.member, operated).await;
    assert_eq!(done["next_point"], Value::Null);
    assert_eq!(done["needs"], json!([]));
}

#[laravel::test]
async fn the_link_goes_with_its_space(app: Application) {
    let org = org().await;
    let id = draft(&app, &org, "Scan-Service", "design").await;
    link(&app, &org.lead, id, Some(org.second)).await;
    let space = org.second;
    laravel::db::query!("DELETE FROM spaces WHERE id = {space}")
        .statement()
        .await
        .unwrap();
    let after = project(&app, &org.lead, id).await;
    assert_eq!(after["linked"], false, "{after}");
    let (status, body) = link(&app, &org.lead, id, Some(org.space)).await;
    assert_eq!(status, 200, "a new space may follow: {body}");
}
