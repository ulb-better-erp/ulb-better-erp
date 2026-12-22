//! Bundle `requirements` (#72; ANF-01, ANF-07): requirement documents in
//! versions that never change, approvals given to a version and recorded as
//! released by the workflow, images of the space with markers. The pure
//! rules are tested in `crates/bundles/requirements/src/lib_tests.rs`;
//! these tests check the store and the doors with the rights of the caller.

mod doors;

use app::bundles::files::upload;
use app::bundles::requirements::{Requirement, RequirementVersion};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{self, set_switch};
use app::roles::Role;
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_bundle_files::Origin;

// Fixture --------------------------------------------------------------------

/// A department with two teams, each with a space; the lead of team one
/// (role Leitung: writes requirements there); the head of the department
/// (role Leitung on it: approves); a member of team one without a role;
/// a stranger of an isolated institute; an administrator. Leitung approves
/// requirements; requirements run on a workflow whose release needs it.
struct Org {
    admin: User,
    lead: User,
    head: User,
    member: User,
    stranger: User,
    space: Space,
    other_space: Space,
}

async fn kind(key: &str, isolated: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: key == "team"
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

fn workflow() -> Value {
    json!({
        "states": [
            { "key": "entwurf", "label": "Entwurf", "category": "todo" },
            { "key": "pruefung", "label": "In Prüfung", "category": "in_progress" },
            { "key": "freigegeben", "label": "Freigegeben", "category": "done" }
        ],
        "initial": "entwurf",
        "transitions": [
            { "key": "einreichen", "label": "Zur Prüfung geben", "from": ["entwurf"], "to": "pruefung" },
            { "key": "freigeben", "label": "Version freigeben", "from": ["pruefung"], "to": "freigegeben",
              "conditions": [{ "type": "hook", "key": "approvals.approved" }],
              "post_functions": [{ "type": "hook", "key": "requirements.release" }] },
            { "key": "neue_version", "label": "Neue Version prüfen", "from": ["freigegeben"], "to": "pruefung" }
        ]
    })
}

async fn org(app: &Application) -> laravel::Result<Org> {
    let team_kind = kind("team", false).await?;
    let root = unit(None, &kind("directorate", false).await?, "Organisation").await?;
    let department = unit(Some(&root), &kind("department", false).await?, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let other_team = unit(Some(&department), &team_kind, "Team Katalog").await?;
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institute").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institute team").await?;
    let admin = join(&root).await?;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, admin.id, root.id).await?;
    let lead = join(&team).await?;
    let not_root_only = |entry: &app::roles::PermissionEntry| !entry.root_only;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, lead.id, team.id).await?;
    let head = join(&department).await?;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, head.id, department.id).await?;
    let leitung = Role::first_where(Role::name.eq(app::roles::LEAD))
        .await?
        .or_abort(500)?
        .id;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await?;
    let other_space = create!(Space {
        team_id: other_team.id,
        name: "Katalog",
        class: "V2"
    })
    .await?;
    let org = Org {
        member: join(&team).await?,
        stranger: join(&institute_team).await?,
        admin,
        lead,
        head,
        space,
        other_space,
    };
    let (status, body) = call(
        app,
        &org.admin,
        "approvals.rules.store",
        &json!({ "role_id": leitung, "artifact_type": "REQ" }),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let (status, created) = call(
        app,
        &org.admin,
        "workflows.store",
        &json!({ "key": "anforderung", "name": "Anforderung", "definition": workflow() }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let binding = json!({ "artifact_type": "REQ", "workflow_id": created["id"] });
    assert_eq!(
        call(app, &org.admin, "workflows.bindings.update", &binding).await.0,
        200
    );
    Ok(org)
}

async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    doors::rest(app, user, command, input).await
}

fn sections() -> Value {
    json!([
        { "key": "1", "heading": "Ziel", "text": "Gemerkte Titel lassen sich exportieren." },
        { "key": "2", "heading": "Anforderungen" },
        { "key": "2.1", "text": "Export als RIS und BibTeX." }
    ])
}

async fn store(app: &Application, user: &User, space: u64, title: &str, sections: Value) -> (u16, Value) {
    let input = json!({ "space_id": space, "title": title, "sections": sections });
    call(app, user, "requirements.store", &input).await
}

async fn save(app: &Application, user: &User, id: &Value, base: i32, sections: Value) -> (u16, Value) {
    let input =
        json!({ "requirement_id": id, "base_version": base, "title": "Merkliste exportieren", "sections": sections });
    call(app, user, "requirements.update", &input).await
}

async fn show(app: &Application, user: &User, id: &Value) -> (u16, Value) {
    call(app, user, "requirements.show", &json!({ "requirement_id": id })).await
}

// Versions -------------------------------------------------------------------

#[laravel::test]
async fn a_requirement_is_written_in_versions_that_never_change_req_anf_01_1_61da(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (status, created) = store(&app, &org.lead, org.space.id, " Merkliste exportieren ", sections()).await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["ref"], format!("REQ-{}", created["id"]));
    assert_eq!(created["version"]["title"], "Merkliste exportieren");
    assert_eq!(created["current_version"], 1);
    assert_eq!(
        created["state"], "Entwurf",
        "the workflow's initial state before the first transition"
    );
    let id = created["id"].clone();
    let mut next = sections();
    next[2]["text"] = json!("Export als RIS, BibTeX und CSL-JSON.");
    next.as_array_mut()
        .or_abort(500)?
        .push(json!({ "key": "2.2", "text": "Umlaute bleiben erhalten." }));
    let (status, saved) = save(&app, &org.lead, &id, 1, next.clone()).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["current_version"], 2);
    assert_eq!(saved["versions"][0]["number"], 2);
    assert_eq!(
        saved["versions"][0]["changes"],
        json!({ "added": ["2.2"], "changed": ["2.1"], "removed": [] })
    );
    assert_eq!(saved["versions"][1]["changes"]["added"], json!(["1", "2", "2.1"]));
    // A save on top of an old version or without a change is refused, and
    // the stored versions stay as they were.
    let (status, stale) = save(&app, &org.lead, &id, 1, sections()).await;
    assert_eq!(status, 409, "{stale}");
    assert!(stale["message"].as_str().unwrap_or("").contains("Version 2"), "{stale}");
    assert_eq!(save(&app, &org.lead, &id, 2, next).await.0, 409);
    let (status, first) = call(
        &app,
        &org.member,
        "requirements.show",
        &json!({ "requirement_id": id, "version": 1 }),
    )
    .await;
    assert_eq!(status, 200, "{first}");
    assert_eq!(first["version"]["sections"][2]["text"], "Export als RIS und BibTeX.");
    assert_eq!(first["current_version"], 2);
    let number = id.as_u64().or_abort(500)?;
    assert_eq!(
        RequirementVersion::query()
            .filter(RequirementVersion::requirement_id.eq(number))
            .count()
            .await?,
        2
    );
    assert_eq!(
        call(
            &app,
            &org.member,
            "requirements.show",
            &json!({ "requirement_id": id, "version": 3 })
        )
        .await
        .0,
        404
    );
    Ok(())
}

#[laravel::test]
async fn every_problem_of_a_version_is_named_at_once_req_anf_01_1_61da(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (status, body) = store(
        &app,
        &org.lead,
        org.space.id,
        " ",
        json!([{ "key": "2", "text": "b" }, { "key": "1", "text": "a" }, { "key": "x" }]),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    let message = body["message"].as_str().unwrap_or("");
    for part in [
        "title: Der Titel fehlt.",
        "sections.1.key: 1 steht nach 2",
        "sections.2.key:",
        "sections.2: Überschrift",
    ] {
        assert!(message.contains(part), "{part} in {message}");
    }
    assert_eq!(Requirement::query().count().await?, 0);
    let (status, body) = store(
        &app,
        &org.lead,
        org.space.id,
        "x",
        json!([{ "key": "1", "text": "a", "extra": 1 }]),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    Ok(())
}

// Rights ---------------------------------------------------------------------

#[laravel::test]
async fn only_writers_of_the_space_write_and_only_who_sees_it_reads_req_anf_01_1_61da(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste exportieren", sections()).await;
    let id = created["id"].clone();
    // A member reads, but neither writes nor saves.
    assert_eq!(show(&app, &org.member, &id).await.0, 200);
    assert_eq!(store(&app, &org.member, org.space.id, "Neu", sections()).await.0, 403);
    assert_eq!(
        save(&app, &org.member, &id, 1, json!([{ "key": "1", "text": "anders" }]))
            .await
            .0,
        403
    );
    let (_, read) = show(&app, &org.member, &id).await;
    assert_eq!(read["may_write"], false);
    assert_eq!(show(&app, &org.lead, &id).await.1["may_write"], true);
    // The lead of team one does not write in team two's space.
    assert_eq!(
        store(&app, &org.lead, org.other_space.id, "Neu", sections()).await.0,
        403
    );
    // A stranger learns nothing: hidden and missing answer alike.
    let (hidden_status, hidden) = show(&app, &org.stranger, &id).await;
    let (missing_status, missing) = show(&app, &org.stranger, &json!(999_999)).await;
    assert_eq!((hidden_status, &hidden), (missing_status, &missing));
    assert_eq!(hidden_status, 404);
    assert_eq!(save(&app, &org.stranger, &id, 1, sections()).await.0, 404);
    assert_eq!(store(&app, &org.stranger, org.space.id, "Neu", sections()).await.0, 404);
    let (_, listed) = call(&app, &org.stranger, "requirements.index", &json!({})).await;
    assert_eq!(listed["requirements"], json!([]));
    let (_, listed) = call(&app, &org.member, "requirements.index", &json!({})).await;
    assert_eq!(listed["requirements"][0]["ref"], created["ref"]);
    let (status, _) = call(
        &app,
        &org.stranger,
        "requirements.space",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(status, 404);
    let (_, of_space) = call(
        &app,
        &org.head,
        "requirements.space",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(of_space["requirements"].as_array().map(Vec::len), Some(1));
    let (_, of_other) = call(
        &app,
        &org.head,
        "requirements.space",
        &json!({ "space_id": org.other_space.id }),
    )
    .await;
    assert_eq!(of_other["requirements"], json!([]));
    Ok(())
}

#[laravel::test]
async fn the_switch_of_a_space_stops_its_requirements_req_anf_01_1_61da(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste exportieren", sections()).await;
    let id = created["id"].clone();
    set_switch("requirements", org.space.id, false).await?;
    assert_ne!(show(&app, &org.member, &id).await.0, 200);
    assert_ne!(store(&app, &org.lead, org.space.id, "Neu", sections()).await.0, 201);
    let (_, listed) = call(&app, &org.member, "requirements.index", &json!({})).await;
    assert_eq!(listed["requirements"], json!([]));
    let page = app.get(format!("/requirements/{id}")).acting_as(&org.member).await;
    assert_ne!(page.status().as_u16(), 200);
    set_switch("requirements", org.space.id, true).await?;
    assert_eq!(show(&app, &org.member, &id).await.0, 200);
    app.get(format!("/requirements/{id}"))
        .acting_as(&org.member)
        .await
        .assert_ok();
    app.get("/requirements").acting_as(&org.member).await.assert_ok();
    Ok(())
}

/// The forms take their limits from the page; a missing limit would let the
/// browser send what the server refuses (found by the changed-line mutants).
#[laravel::test]
async fn both_pages_carry_the_limits_the_server_checks(app: Application) -> laravel::Result<()> {
    use ulb_bundle_requirements as rules;
    let org = org(&app).await?;
    let limits = json!({
        "title": rules::MAX_TITLE_CHARS, "sections": rules::MAX_SECTIONS, "heading": rules::MAX_HEADING_CHARS,
        "text": rules::MAX_TEXT_CHARS, "images": rules::MAX_IMAGES, "markers": rules::MAX_MARKERS,
        "label": rules::MAX_LABEL_CHARS, "scale": rules::SCALE, "intake_name": rules::MAX_INTAKE_NAME_CHARS,
    });
    app.get("/requirements")
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("limits", limits.clone());
    let (_, created) = store(&app, &org.lead, org.space.id, "Grenzen zeigen", sections()).await;
    app.get(format!("/requirements/{}", created["id"]))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("limits", limits);
    Ok(())
}

// Approvals ------------------------------------------------------------------

async fn transition(app: &Application, user: &User, artifact: &str, key: &str) -> (u16, Value) {
    let input = json!({ "artifact": artifact, "transition": key });
    call(app, user, "workflows.documents.transition", &input).await
}

async fn approved(app: &Application, user: &User, artifact: &str) -> Value {
    call(app, user, "approvals.show", &json!({ "artifact": artifact }))
        .await
        .1["approved"]
        .clone()
}

#[laravel::test]
async fn approvals_are_given_to_a_version_and_release_it_req_anf_01_2_93d7(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste exportieren", sections()).await;
    let id = created["id"].clone();
    let artifact = created["ref"].as_str().or_abort(500)?.to_owned();
    assert_eq!(transition(&app, &org.lead, &artifact, "einreichen").await.0, 200);
    assert_eq!(show(&app, &org.member, &id).await.1["state"], "In Prüfung");
    // The author holds the role but wrote the version: never approves.
    let approve = json!({ "artifact": artifact });
    assert_eq!(call(&app, &org.lead, "approvals.approve", &approve).await.0, 403);
    assert_eq!(transition(&app, &org.head, &artifact, "freigeben").await.0, 403);
    assert_eq!(call(&app, &org.head, "approvals.approve", &approve).await.0, 200);
    assert_eq!(approved(&app, &org.member, &artifact).await, true);
    let (status, body) = transition(&app, &org.head, &artifact, "freigeben").await;
    assert_eq!(status, 200, "{body}");
    let (_, released) = show(&app, &org.member, &id).await;
    assert_eq!(released["released_version"], 1);
    assert_eq!(released["release_note"], Value::Null);
    assert_eq!(released["versions"][0]["released"], true);
    // The next version waits for its own approvals; version 1 stays the
    // one that is built.
    let mut next = sections();
    next[0]["text"] = json!("Gemerkte Titel lassen sich in Literaturverwaltungen übernehmen.");
    assert_eq!(save(&app, &org.lead, &id, 1, next).await.0, 200);
    assert_eq!(approved(&app, &org.member, &artifact).await, false);
    let (_, waiting) = show(&app, &org.member, &id).await;
    assert_eq!(waiting["released_version"], 1);
    assert_eq!(
        waiting["release_note"],
        "Umgesetzt wird Version 1. Version 2 wartet noch auf Freigabe."
    );
    assert_eq!(waiting["versions"][1]["released"], true);
    assert_eq!(waiting["versions"][0]["released"], false);
    // Through the workflow again: approved anew, released as version 2.
    assert_eq!(transition(&app, &org.lead, &artifact, "neue_version").await.0, 200);
    assert_eq!(transition(&app, &org.head, &artifact, "freigeben").await.0, 403);
    assert_eq!(call(&app, &org.head, "approvals.approve", &approve).await.0, 200);
    assert_eq!(transition(&app, &org.head, &artifact, "freigeben").await.0, 200);
    let (_, done) = show(&app, &org.member, &id).await;
    assert_eq!(
        (done["released_version"].clone(), done["release_note"].clone()),
        (json!(2), Value::Null)
    );
    Ok(())
}

#[laravel::test]
async fn every_author_of_a_version_is_a_writer_req_anf_01_2_93d7(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste exportieren", sections()).await;
    let id = created["id"].clone();
    let artifact = created["ref"].as_str().or_abort(500)?.to_owned();
    // The head writes version 2: now neither the lead nor the head approves.
    let mut next = sections();
    next[2]["text"] = json!("Export als RIS.");
    assert_eq!(save(&app, &org.head, &id, 1, next).await.0, 200);
    let approve = json!({ "artifact": artifact });
    assert_eq!(call(&app, &org.head, "approvals.approve", &approve).await.0, 403);
    assert_eq!(call(&app, &org.lead, "approvals.approve", &approve).await.0, 403);
    let source = app::bundles::approvals::writer_source("REQ").or_abort(500)?;
    let writers = (source.writers)(id.as_u64().or_abort(500)?).await?;
    assert_eq!(writers.into_iter().collect::<Vec<_>>(), {
        let mut both = vec![org.lead.id, org.head.id];
        both.sort_unstable();
        both
    });
    assert!((source.writers)(999_999).await?.is_empty());
    Ok(())
}

// Images ---------------------------------------------------------------------

fn with_image(file: u64) -> Value {
    json!([{ "key": "1", "text": "Der Fokus springt an den Seitenanfang.", "images": [{ "file_id": file,
        "alt": "Trefferliste", "markers": [
            { "shape": "arrow", "from": { "x": 850, "y": 450 }, "to": { "x": 700, "y": 230 }, "label": "hier" },
            { "shape": "circle", "from": { "x": 0, "y": 0 }, "to": { "x": 100, "y": 100 } }
        ] }] }])
}

#[laravel::test]
async fn images_are_files_of_the_space_and_carry_markers_req_anf_07_1_1dec(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    let file = upload(
        org.lead.id,
        org.space.id,
        "Trefferliste.png",
        png.clone(),
        Origin::Upload,
    )
    .await?;
    let other = upload(org.admin.id, org.other_space.id, "Fremd.png", png, Origin::Upload).await?;
    let (status, created) = store(
        &app,
        &org.lead,
        org.space.id,
        "Barrierefreie Trefferliste",
        with_image(file.id),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let image = &created["version"]["sections"][0]["images"][0];
    assert_eq!(image["file_id"], file.id);
    assert_eq!(image["markers"][0]["shape"], "arrow");
    assert_eq!(image["markers"][0]["label"], "hier");
    assert_eq!(image["markers"][1]["label"], "");
    // A file of another space, a missing file, a marker off the image.
    let (status, body) = store(&app, &org.lead, org.space.id, "Fremd", with_image(other.id)).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or("")
            .contains(&format!("Bild {}", other.id)),
        "{body}"
    );
    assert_eq!(
        store(&app, &org.lead, org.space.id, "Fehlt", with_image(999_999))
            .await
            .0,
        422
    );
    let mut off = with_image(file.id);
    off[0]["images"][0]["markers"][0]["to"]["x"] = json!(1001);
    let (status, body) = store(&app, &org.lead, org.space.id, "Daneben", off).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or("")
            .contains("sections.0.images.0.markers.0.to"),
        "{body}"
    );
    let mut script = with_image(file.id);
    script[0]["images"][0]["markers"][0]["svg"] = json!("<script>alert(1)</script>");
    assert_eq!(store(&app, &org.lead, org.space.id, "Skript", script).await.0, 422);
    // The page shows the image through the space's files.
    app.get(format!("/files/spaces/{}/{}", org.space.id, file.id))
        .acting_as(&org.member)
        .await
        .assert_ok();
    Ok(())
}

// Badges and search ----------------------------------------------------------

#[laravel::test]
async fn a_requirement_is_a_badge_and_a_search_hit_for_who_sees_it_req_anf_01_1_61da(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste exportieren", sections()).await;
    let reference = created["ref"].as_str().or_abort(500)?.to_owned();
    let (status, badges) = call(&app, &org.member, "references.resolve", &json!({ "ids": reference })).await;
    assert_eq!(status, 200, "{badges}");
    let badge = badges.to_string();
    assert!(
        badge.contains("Merkliste exportieren") && badge.contains("noch nicht freigegeben"),
        "{badge}"
    );
    let (_, hidden) = call(&app, &org.stranger, "references.resolve", &json!({ "ids": reference })).await;
    assert!(!hidden.to_string().contains("Merkliste"), "{hidden}");
    let (_, found) = call(&app, &org.member, "search.index", &json!({ "q": "Merkliste" })).await;
    assert!(
        found.to_string().contains(&format!("/requirements/{}", created["id"])),
        "{found}"
    );
    let (_, none) = call(&app, &org.stranger, "search.index", &json!({ "q": "Merkliste" })).await;
    assert!(!none.to_string().contains("/requirements/"), "{none}");
    Ok(())
}

// Doors ----------------------------------------------------------------------

const COMMANDS: [&str; 8] = [
    "requirements.index",
    "requirements.intake.update",
    "requirements.intakes.list",
    "requirements.show",
    "requirements.space",
    "requirements.store",
    "requirements.submit",
    "requirements.update",
];

async fn door_call(app: &Application, door: usize, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    if door == 0 {
        doors::rest(app, user, command, input).await
    } else {
        doors::tool(app, user, command, input).await
    }
}

#[laravel::test]
async fn every_command_answers_alike_through_rest_and_mcp(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let mut called = Vec::new();
    for door in 0..2 {
        let mut run = async |user: &User, name: &str, input: Value| {
            called.push(name.to_owned());
            door_call(&app, door, user, name, &input).await
        };
        let input = json!({ "space_id": org.space.id, "title": format!("Tür {door}"), "sections": sections() });
        let (status, created) = run(&org.lead, "requirements.store", input).await;
        assert_eq!(status, 201, "door {door}: {created}");
        let id = created["id"].clone();
        let mut next = sections();
        next[2]["text"] = json!(format!("Tür {door}"));
        let input = json!({ "requirement_id": id, "base_version": 1, "title": "Neu", "sections": next });
        let (status, saved) = run(&org.lead, "requirements.update", input).await;
        assert_eq!(
            (status, &saved["current_version"]),
            (200, &json!(2)),
            "door {door}: {saved}"
        );
        let (status, shown) = run(
            &org.member,
            "requirements.show",
            json!({ "requirement_id": id, "version": 1 }),
        )
        .await;
        assert_eq!(
            (status, &shown["version"]["number"]),
            (200, &json!(1)),
            "door {door}: {shown}"
        );
        let (status, listed) = run(&org.member, "requirements.index", json!({})).await;
        assert_eq!(status, 200, "door {door}: {listed}");
        let (status, listed) = run(&org.member, "requirements.space", json!({ "space_id": org.space.id })).await;
        assert_eq!(status, 200, "door {door}: {listed}");
        let input = json!({ "space_id": org.space.id, "name": format!("Tür {door}"), "open": true });
        let (status, intake) = run(&org.lead, "requirements.intake.update", input).await;
        assert_eq!(status, 200, "door {door}: {intake}");
        let (status, listed) = run(&org.stranger, "requirements.intakes.list", json!({})).await;
        assert_eq!(listed["intakes"], json!([intake]), "door {door}: {status}");
        let input = json!({ "intake_id": intake["id"], "title": "Eingereicht", "sections": sections() });
        let (status, submitted) = run(&org.stranger, "requirements.submit", input).await;
        assert_eq!(status, 201, "door {door}: {submitted}");
    }
    called.sort();
    called.dedup();
    assert_eq!(
        called,
        COMMANDS.map(str::to_owned).to_vec(),
        "every command ran on both doors"
    );
    let names: Vec<&str> = registry::commands()
        .into_iter()
        // The chain's commands answer alike in tests/requirement_chain.rs.
        .filter(|command| command.bundle == "requirements" && !command.name.starts_with("requirements.chain"))
        .map(|command| command.name)
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, COMMANDS.to_vec(), "the list names every command of the bundle");

    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste", sections()).await;
    let id = created["id"].clone();
    for (user, name, input) in [
        (
            &org.member,
            "requirements.store",
            json!({ "space_id": org.space.id, "title": "x", "sections": sections() }),
        ),
        (
            &org.lead,
            "requirements.store",
            json!({ "space_id": org.space.id, "title": "", "sections": [] }),
        ),
        (&org.stranger, "requirements.show", json!({ "requirement_id": id })),
        (
            &org.member,
            "requirements.show",
            json!({ "requirement_id": id, "version": 9 }),
        ),
        (
            &org.lead,
            "requirements.update",
            json!({ "requirement_id": id, "base_version": 7, "title": "x", "sections": sections() }),
        ),
        (
            &org.member,
            "requirements.update",
            json!({ "requirement_id": id, "base_version": 1, "title": "x", "sections": sections() }),
        ),
        (&org.stranger, "requirements.space", json!({ "space_id": org.space.id })),
        (
            &org.member,
            "requirements.intake.update",
            json!({ "space_id": org.space.id, "name": "x", "open": true }),
        ),
        (
            &org.stranger,
            "requirements.submit",
            json!({ "intake_id": 999_999, "title": "x", "sections": sections() }),
        ),
        (
            &org.stranger,
            "requirements.update",
            json!({ "requirement_id": id, "base_version": 1, "title": "x", "sections": sections() }),
        ),
    ] {
        let rest = door_call(&app, 0, user, name, &input).await;
        let mcp = door_call(&app, 1, user, name, &input).await;
        assert!(rest.0 >= 400, "{name} {input}: {rest:?}");
        assert_eq!(
            (rest.0, &rest.1["message"]),
            (mcp.0, &mcp.1["message"]),
            "{name} {input}"
        );
    }
    Ok(())
}

#[laravel::test]
async fn the_page_shows_any_version_and_refuses_an_unknown_one_req_anf_01_1_61da(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Merkliste exportieren", sections()).await;
    let id = created["id"].clone();
    let mut next = sections();
    next[2]["text"] = json!("Export als RIS.");
    assert_eq!(save(&app, &org.lead, &id, 1, next).await.0, 200);
    for (query, status) in [
        ("", 200),
        ("?version=1", 200),
        ("?version=2", 200),
        ("?version=3", 404),
        ("?version=x", 404),
    ] {
        let page = app
            .get(format!("/requirements/{id}{query}"))
            .acting_as(&org.member)
            .await;
        assert_eq!(page.status().as_u16(), status, "{query}");
    }
    assert_eq!(
        app.get(format!("/requirements/{id}"))
            .acting_as(&org.stranger)
            .await
            .status()
            .as_u16(),
        404
    );
    // The list offers the form only in spaces the viewer writes in.
    app.get("/requirements")
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .component("requirements/Index")
        .equals("writableSpaces", json!([{ "id": org.space.id, "name": "Discovery" }]));
    app.get("/requirements")
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("writableSpaces", json!([]));
    // No version of that number: as an unknown object. Not a version
    // number at all: the schema refuses it (#882).
    for (version, expected) in [
        (json!(999), 404),
        (json!("x"), 422),
        (json!(-1), 422),
        (json!(1.5), 422),
    ] {
        let (status, _) = call(
            &app,
            &org.member,
            "requirements.show",
            &json!({ "requirement_id": id, "version": version }),
        )
        .await;
        assert_eq!(status, expected, "{version}");
    }
    Ok(())
}

// Submissions (#74) ----------------------------------------------------------

async fn open_intake(app: &Application, org: &Org, open: bool) -> Value {
    let input = json!({ "space_id": org.space.id, "name": "Anforderungen an Discovery", "open": open });
    let (status, intake) = call(app, &org.lead, "requirements.intake.update", &input).await;
    assert_eq!(status, 200, "{intake}");
    intake
}

async fn submit(app: &Application, user: &User, intake: &Value, sections: Value) -> (u16, Value) {
    let input = json!({ "intake_id": intake, "title": "Fernleihe sichtbar machen", "sections": sections });
    call(app, user, "requirements.submit", &input).await
}

async fn intakes(app: &Application, user: &User) -> Value {
    call(app, user, "requirements.intakes.list", &json!({})).await.1["intakes"].clone()
}

#[laravel::test]
async fn whoever_is_not_in_the_team_submits_through_an_open_intake_req_anf_11_1_b5ed(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, team_only) = store(&app, &org.lead, org.space.id, "Nur fürs Team", sections()).await;
    assert_eq!(intakes(&app, &org.stranger).await, json!([]));
    // Only who manages the space opens its intake.
    let input = json!({ "space_id": org.space.id, "name": "Anforderungen", "open": true });
    assert_eq!(
        call(&app, &org.member, "requirements.intake.update", &input).await.0,
        403
    );
    assert_eq!(
        call(&app, &org.stranger, "requirements.intake.update", &input).await.0,
        404
    );
    let bad = json!({ "space_id": org.space.id, "name": " ", "open": true });
    assert_eq!(call(&app, &org.lead, "requirements.intake.update", &bad).await.0, 422);
    let intake = open_intake(&app, &org, true).await;
    assert_eq!(intakes(&app, &org.stranger).await, json!([intake]));
    // A submission names every problem and carries no images.
    let mut with_image = sections();
    with_image[0]["images"] = json!([{ "file_id": 1, "alt": "Skizze" }]);
    let (status, refused) = submit(&app, &org.stranger, &intake["id"], with_image).await;
    assert_eq!(status, 422, "{refused}");
    assert!(
        refused["message"]
            .as_str()
            .unwrap_or_default()
            .contains("Einreichung trägt keine Bilder"),
        "{refused}"
    );
    let (status, submitted) = submit(&app, &org.stranger, &intake["id"], sections()).await;
    assert_eq!(status, 201, "{submitted}");
    let id = submitted["id"].clone();
    // The submitter reads it under the intake's name, nothing of the team.
    assert_eq!(submitted["space"]["name"], "Anforderungen an Discovery");
    assert_eq!(
        (&submitted["sees_space"], &submitted["may_write"], &submitted["state"]),
        (&json!(false), &json!(false), &Value::Null)
    );
    assert_eq!(
        submitted["submitted"],
        json!({ "intake": "Anforderungen an Discovery", "mine": true })
    );
    let (_, listed) = call(&app, &org.stranger, "requirements.index", &json!({})).await;
    assert_eq!(listed["requirements"].as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!(listed["requirements"][0]["space"]["name"], "Anforderungen an Discovery");
    assert_eq!(show(&app, &org.stranger, &team_only["id"]).await.0, 404);
    assert_eq!(save(&app, &org.stranger, &id, 1, sections()).await.0, 404);
    app.get(format!("/requirements/{id}"))
        .acting_as(&org.stranger)
        .await
        .assert_ok();
    // The team sees where it came from.
    let (_, seen) = show(&app, &org.member, &id).await;
    assert_eq!(
        seen["submitted"],
        json!({ "intake": "Anforderungen an Discovery", "mine": false })
    );
    assert_eq!((&seen["sees_space"], &seen["state"]), (&json!(true), &json!("Entwurf")));
    // A closed intake takes nothing; the submitter still reads their own.
    open_intake(&app, &org, false).await;
    assert_eq!(intakes(&app, &org.stranger).await, json!([]));
    assert_eq!(submit(&app, &org.stranger, &intake["id"], sections()).await.0, 404);
    assert_eq!(show(&app, &org.stranger, &id).await.0, 200);
    // A switched-off space hides its intake.
    open_intake(&app, &org, true).await;
    set_switch("requirements", org.space.id, false).await?;
    assert_eq!(intakes(&app, &org.stranger).await, json!([]));
    assert_eq!(submit(&app, &org.stranger, &intake["id"], sections()).await.0, 404);
    Ok(())
}

#[laravel::test]
async fn the_switch_of_the_intakes_space_refuses_a_submission_at_the_door_req_anf_11_1_b5ed(
    app: Application,
) -> laravel::Result<()> {
    // The intake's own space, not the first space: who sees a switched-off
    // space hears `403` from the door, everyone else the `404` of the intake.
    let org = org(&app).await?;
    let input = json!({ "space_id": org.other_space.id, "name": "Anforderungen an Katalog", "open": true });
    let (status, intake) = call(&app, &org.head, "requirements.intake.update", &input).await;
    assert_eq!(status, 200, "{intake}");
    set_switch("requirements", org.other_space.id, false).await?;
    let (status, refused) = submit(&app, &org.head, &intake["id"], sections()).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(submit(&app, &org.stranger, &intake["id"], sections()).await.0, 404);
    assert_eq!(submit(&app, &org.head, &json!(u32::MAX), sections()).await.0, 404);
    Ok(())
}

#[laravel::test]
async fn a_submission_enters_the_approval_workflow_req_anf_11_1_b5ed(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let intake = open_intake(&app, &org, true).await;
    let (_, submitted) = submit(&app, &org.stranger, &intake["id"], sections()).await;
    let artifact = submitted["ref"].as_str().or_abort(500)?.to_owned();
    assert_eq!(transition(&app, &org.lead, &artifact, "einreichen").await.0, 200);
    // The submitter wrote version 1: one of its writers.
    let source = app::bundles::approvals::writer_source("REQ").or_abort(500)?;
    let writers = (source.writers)(submitted["id"].as_u64().or_abort(500)?).await?;
    assert!(writers.contains(&org.stranger.id), "{writers:?}");
    let approve = json!({ "artifact": artifact });
    assert_ne!(call(&app, &org.stranger, "approvals.approve", &approve).await.0, 200);
    assert_eq!(call(&app, &org.head, "approvals.approve", &approve).await.0, 200);
    assert_eq!(transition(&app, &org.head, &artifact, "freigeben").await.0, 200);
    let (_, released) = show(&app, &org.stranger, &submitted["id"]).await;
    assert_eq!(released["released_version"], 1, "{released}");
    // The page offers the intake to everyone and its settings to who
    // manages the space.
    app.get("/requirements")
        .acting_as(&org.stranger)
        .await
        .assert_inertia()
        .equals("intakes", json!([intake]))
        .equals("managed", json!([]));
    app.get("/requirements")
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals(
            "managed",
            json!([{ "id": org.space.id, "name": "Discovery", "intake": intake }]),
        );
    Ok(())
}

// Penpot links (#79, bundle penpot-link) ------------------------------------

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const DESIGN: &str = "https://design.penpot.app/#/workspace?team-id=1&file-id=502b4555-3f5f-807a-8008-846dcb0f4417";

async fn link(app: &Application, user: &User, id: &Value, url: &str, preview: Option<u64>) -> (u16, Value) {
    let input = json!({ "requirement_id": id, "url": url, "title": "Trefferliste", "preview_file_id": preview });
    call(app, user, "penpot_link.store", &input).await
}

async fn links(app: &Application, user: &User, id: &Value) -> (u16, Value) {
    call(app, user, "penpot_link.list", &json!({ "requirement_id": id })).await
}

#[laravel::test]
async fn a_requirement_links_penpot_designs_with_title_and_preview_req_anf_10_1_e246(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Trefferliste", sections()).await;
    let id = created["id"].clone();
    let image = upload(org.lead.id, org.space.id, "entwurf.png", PNG.to_vec(), Origin::Upload).await?;
    let text = upload(org.lead.id, org.space.id, "notiz.txt", b"x".to_vec(), Origin::Upload).await?;
    let foreign = upload(
        org.admin.id,
        org.other_space.id,
        "fremd.png",
        PNG.to_vec(),
        Origin::Upload,
    )
    .await?;
    // Only designs of our Penpot, previews only images of the space.
    let (status, refused) = link(&app, &org.lead, &id, "https://evil.example/?file-id=1", Some(text.id)).await;
    assert_eq!(status, 422, "{refused}");
    let message = refused["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("url: ") && message.contains(&format!("preview_file_id: {}", text.id)),
        "{message}"
    );
    assert_eq!(link(&app, &org.lead, &id, DESIGN, Some(foreign.id)).await.0, 422);
    // Rights: writers link, readers read, strangers learn nothing.
    assert_eq!(link(&app, &org.member, &id, DESIGN, None).await.0, 403);
    assert_eq!(link(&app, &org.stranger, &id, DESIGN, None).await.0, 404);
    let (status, linked) = link(&app, &org.lead, &id, DESIGN, Some(image.id)).await;
    assert_eq!(status, 201, "{linked}");
    assert_eq!(
        linked["links"][0]["preview_url"],
        format!("/files/spaces/{}/{}", org.space.id, image.id)
    );
    assert_eq!(
        (&linked["may_write"], &linked["host"]),
        (&json!(true), &json!("design.penpot.app"))
    );
    assert_eq!(
        link(&app, &org.lead, &id, DESIGN, None).await.0,
        422,
        "one link per design"
    );
    let (status, read) = links(&app, &org.member, &id).await;
    assert_eq!(
        (status, &read["links"], &read["may_write"]),
        (200, &linked["links"], &json!(false))
    );
    assert_eq!(links(&app, &org.stranger, &id).await.0, 404);
    // Removing: writers only, and only links of this requirement.
    let link_id = linked["links"][0]["id"].clone();
    let remove = json!({ "requirement_id": id, "link_id": link_id });
    assert_eq!(call(&app, &org.member, "penpot_link.destroy", &remove).await.0, 403);
    let (_, other) = store(&app, &org.lead, org.space.id, "Andere", sections()).await;
    let wrong = json!({ "requirement_id": other["id"], "link_id": link_id });
    assert_eq!(call(&app, &org.lead, "penpot_link.destroy", &wrong).await.0, 404);
    let (status, left) = call(&app, &org.lead, "penpot_link.destroy", &remove).await;
    assert_eq!((status, &left["links"]), (200, &json!([])));
    Ok(())
}

#[laravel::test]
async fn a_submitter_reads_the_links_without_the_space_s_files_req_anf_10_1_e246(
    app: Application,
) -> laravel::Result<()> {
    let org = org(&app).await?;
    let intake = open_intake(&app, &org, true).await;
    let (_, submitted) = submit(&app, &org.stranger, &intake["id"], sections()).await;
    let id = submitted["id"].clone();
    let image = upload(org.lead.id, org.space.id, "entwurf.png", PNG.to_vec(), Origin::Upload).await?;
    assert_eq!(link(&app, &org.lead, &id, DESIGN, Some(image.id)).await.0, 201);
    let (status, read) = links(&app, &org.stranger, &id).await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["links"][0]["url"], DESIGN);
    assert_eq!(
        (&read["links"][0]["preview_url"], &read["may_write"]),
        (&Value::Null, &json!(false))
    );
    assert_eq!(link(&app, &org.stranger, &id, DESIGN, None).await.0, 404);
    Ok(())
}

#[laravel::test]
async fn every_penpot_command_answers_alike_through_rest_and_mcp(app: Application) -> laravel::Result<()> {
    let org = org(&app).await?;
    let (_, created) = store(&app, &org.lead, org.space.id, "Trefferliste", sections()).await;
    let id = created["id"].clone();
    let mut called = Vec::new();
    for door in 0..2 {
        let url = DESIGN.replace("502b4555", if door == 0 { "602b4555" } else { "702b4555" });
        let input = json!({ "requirement_id": id, "url": url, "title": "Tür" });
        let (status, linked) = door_call(&app, door, &org.lead, "penpot_link.store", &input).await;
        assert_eq!(status, 201, "door {door}: {linked}");
        let (status, read) = door_call(
            &app,
            door,
            &org.member,
            "penpot_link.list",
            &json!({ "requirement_id": id }),
        )
        .await;
        assert_eq!(status, 200, "door {door}: {read}");
        let last = linked["links"]
            .as_array()
            .and_then(|all| all.last())
            .map(|link| link["id"].clone());
        let input = json!({ "requirement_id": id, "link_id": last });
        let (status, left) = door_call(&app, door, &org.lead, "penpot_link.destroy", &input).await;
        assert_eq!(status, 200, "door {door}: {left}");
        called.extend(["penpot_link.destroy", "penpot_link.list", "penpot_link.store"]);
    }
    let mut names: Vec<&str> = registry::commands()
        .into_iter()
        .filter(|command| command.bundle == "penpot-link")
        .map(|command| command.name)
        .collect();
    names.sort_unstable();
    called.sort_unstable();
    called.dedup();
    assert_eq!(names, called, "every command of the bundle ran on both doors");
    for (user, name, input) in [
        (
            &org.member,
            "penpot_link.store",
            json!({ "requirement_id": id, "url": DESIGN, "title": "x" }),
        ),
        (
            &org.lead,
            "penpot_link.store",
            json!({ "requirement_id": id, "url": "", "title": "" }),
        ),
        (&org.stranger, "penpot_link.list", json!({ "requirement_id": id })),
        (
            &org.lead,
            "penpot_link.destroy",
            json!({ "requirement_id": id, "link_id": 999_999 }),
        ),
    ] {
        let rest = door_call(&app, 0, user, name, &input).await;
        let mcp = door_call(&app, 1, user, name, &input).await;
        assert!(rest.0 >= 400, "{name} {input}: {rest:?}");
        assert_eq!(
            (rest.0, &rest.1["message"]),
            (mcp.0, &mcp.1["message"]),
            "{name} {input}"
        );
    }
    Ok(())
}
