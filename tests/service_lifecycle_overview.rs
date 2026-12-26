//! The lifecycle overview (SLC-01.4, #679): every service the reader may
//! read with its phase and retirement status, and the counts of the
//! practices that are built; a practice not built yet counts nothing,
//! never 0.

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

async fn unit(parent: Option<&OrgUnit>, key: &str, isolated: bool, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: !isolated
    })
    .await
    .unwrap();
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

async fn draft(app: &Application, lead: &User, unit: &OrgUnit, name: &str, visibility: &str) -> u64 {
    let input = json!({
        "owner_unit_id": unit.id,
        "values": { "name": name, "shortDescription": "Ein Dienst.", "visibilityLevel": visibility },
    });
    let (status, body) = doors::rest(app, lead, command("service_catalog.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

async fn overview(app: &Application, user: &User) -> Vec<Value> {
    let (status, body) = doors::rest(app, user, command("service_catalog.lifecycle"), &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body.as_array().unwrap().clone()
}

fn names(rows: &[Value]) -> Vec<&str> {
    rows.iter().map(|row| row["name"].as_str().unwrap()).collect()
}

#[laravel::test]
async fn the_overview_lists_readable_services_with_phase_and_retirement_req_slc_01_17_4dda(app: Application) {
    let root = unit(None, "directorate", false, "ULB").await;
    let lending = unit(Some(&root), "team", false, "Ausleihe").await;
    let outsider = join(&unit(Some(&root), "institute", true, "Institut").await).await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    let private = draft(&app, &lead, &lending, "Ausleihe intern", "privat").await;
    let public = draft(&app, &lead, &lending, "Fernleihe", "öffentlich").await;
    let ending = draft(&app, &lead, &lending, "Mikrofilm", "öffentlich").await;
    let id = ending.cast_signed();
    laravel::db::query!("UPDATE services SET phase = 'operate', retirement = 'announced' WHERE id = {id}")
        .statement()
        .await
        .unwrap();

    let rows = overview(&app, &lead).await;
    assert_eq!(names(&rows), ["Ausleihe intern", "Fernleihe", "Mikrofilm"]);
    let ending_row = rows.iter().find(|row| row["id"] == json!(ending)).unwrap();
    assert_eq!(ending_row["phase_number"], 5);
    assert_eq!(ending_row["phase_label"], "Betreiben");
    assert_eq!(ending_row["status"], "Abgekündigt");
    let public_row = rows.iter().find(|row| row["id"] == json!(public)).unwrap();
    assert_eq!(
        (public_row["phase_number"].clone(), public_row["status"].clone()),
        (json!(1), json!("In Vorbereitung"))
    );

    // The outsider reads the public services only; a private one never appears.
    let seen = overview(&app, &outsider).await;
    assert_eq!(names(&seen), ["Fernleihe", "Mikrofilm"]);
    assert!(seen.iter().all(|row| row["id"] != json!(private)));

    // A hidden unit takes its services out of the overview (#600).
    let (unit_id, by, now) = (lending.id, lead.id, laravel::now().timestamp());
    laravel::db::query!(
        "INSERT INTO v4_flags (artifact_prefix, artifact_number, state, flagged_by, created_at, updated_at)
         VALUES ('ORG', {unit_id}, 'flagged', {by}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(names(&overview(&app, &outsider).await), Vec::<&str>::new());
}

#[laravel::test]
async fn a_practice_not_built_counts_nothing_never_zero(app: Application) {
    let root = unit(None, "directorate", false, "ULB").await;
    let lending = unit(Some(&root), "team", false, "Ausleihe").await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    draft(&app, &lead, &lending, "Fernleihe", "öffentlich").await;
    let rows = overview(&app, &lead).await;
    assert_eq!(
        rows[0]["counts"],
        json!({ "changes": null, "problems": null, "reviews": null })
    );
}

#[laravel::test]
async fn the_overview_page_shows_the_same_services(app: Application) {
    let root = unit(None, "directorate", false, "ULB").await;
    let lending = unit(Some(&root), "team", false, "Ausleihe").await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    draft(&app, &lead, &lending, "Fernleihe", "öffentlich").await;
    let response = app.get("/services/lifecycle").acting_as(&lead).await;
    let page = response.assert_ok().assert_inertia();
    page.component("services/Lifecycle");
    let services = page.prop("services").cloned().expect("services");
    assert_eq!(services.as_array().unwrap().len(), 1);
    assert_eq!(services[0]["name"], "Fernleihe");
}
