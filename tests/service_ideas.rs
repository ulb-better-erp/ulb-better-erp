//! Service ideas from anyone in the library (SLC-09.3, SLC-09.4, #709): a
//! unit opens an idea intake; an idea becomes a private draft in phase 1
//! with its submitter as stakeholder and the intake's opener as product
//! owner, and it lists the readable services with a similar name, never a
//! hidden one.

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

/// Team Ausleihe with its lead, who opens the intake; a colleague in team
/// Digitalisierung submits ideas; an isolated institute's team has a
/// private service nobody in the library reads.
struct Org {
    lending: OrgUnit,
    lead: User,
    colleague: User,
    institute_team: OrgUnit,
    institute_lead: User,
}

async fn org() -> Org {
    let root = unit(None, &kind("directorate", false, false).await, "ULB").await;
    let team = kind("team", false, true).await;
    let lending = unit(Some(&root), &team, "Ausleihe").await;
    let digital = unit(Some(&root), &team, "Digitalisierung").await;
    let institute = unit(Some(&root), &kind("institute", true, false).await, "Institut").await;
    let institute_team = unit(Some(&institute), &team, "Team I").await;
    let lead = join(&lending).await;
    let institute_lead = join(&institute_team).await;
    for (user, unit) in [(&lead, &lending), (&institute_lead, &institute_team)] {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, unit.id)
            .await
            .unwrap();
    }
    Org {
        colleague: join(&digital).await,
        lead,
        lending,
        institute_team,
        institute_lead,
    }
}

async fn open_intake(app: &Application, org: &Org) {
    let input = json!({ "owner_unit_id": org.lending.id, "name": "Ideen für die Ausleihe", "open": true });
    let (status, body) = doors::rest(app, &org.lead, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 200, "{body}");
}

async fn submit(app: &Application, user: &User, unit: u64, name: &str) -> (u16, Value) {
    let input = json!({ "owner_unit_id": unit, "name": name, "short_description": "Eine Idee." });
    doors::rest(app, user, command("service_catalog.ideas.submit"), &input).await
}

async fn store(app: &Application, user: &User, unit: &OrgUnit, name: &str, visibility: &str) -> u64 {
    let input = json!({
        "owner_unit_id": unit.id,
        "values": { "name": name, "shortDescription": "Ein Dienst.", "visibilityLevel": visibility },
    });
    let (status, body) = doors::rest(app, user, command("service_catalog.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn an_idea_becomes_a_draft_with_the_submitter_as_stakeholder_req_slc_09_3_e22e(app: Application) {
    let org = org().await;
    // No intake open: no idea.
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Fernleihe digital").await;
    assert_eq!(status, 404, "a closed or missing intake takes no idea");
    open_intake(&app, &org).await;
    let (status, intakes) = doors::rest(&app, &org.colleague, command("service_catalog.intakes"), &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(intakes["intakes"][0]["owner_unit_id"], org.lending.id);
    assert!(
        intakes["intakes"][0].get("unit").is_none(),
        "the unit's own name stays out"
    );
    assert_eq!(intakes["intakes"][0]["name"], "Ideen für die Ausleihe");

    let (status, body) = submit(&app, &org.colleague, org.lending.id, "Fernleihe digital").await;
    assert_eq!(status, 201, "{body}");
    let id = body["idea"]["id"].as_u64().unwrap();
    assert_eq!(body["idea"]["phase_label"], "Idee");
    // The draft: phase 1, private, product owner the intake's opener.
    let (status, detail) = doors::rest(
        &app,
        &org.lead,
        command("service_catalog.show"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 200, "{detail}");
    assert_eq!(detail["phase"], "idea");
    assert_eq!(detail["visibility"], "privat");
    let (status, parties) = doors::rest(
        &app,
        &org.lead,
        command("service_catalog.parties"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 200, "{parties}");
    let roles: Vec<(u64, String)> = parties["parties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|party| {
            (
                party["user_id"].as_u64().unwrap(),
                party["role"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(roles.contains(&(org.lead.id, "product_owner".to_owned())), "{roles:?}");
    assert!(
        roles.contains(&(org.colleague.id, "stakeholder".to_owned())),
        "{roles:?}"
    );
    let (status, mine) = doors::rest(&app, &org.colleague, command("service_catalog.ideas"), &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(names(&mine["ideas"]), ["Fernleihe digital"]);
    assert_eq!(mine["ideas"][0]["short_description"], "Eine Idee.");
    // Outside the library's institution, the submitter reads the narrow
    // view of their idea, never the private draft.
    let (status, theirs) = submit(&app, &org.institute_lead, org.lending.id, "Institutsidee").await;
    assert_eq!(status, 201, "{theirs}");
    let other = theirs["idea"]["id"].as_u64().unwrap();
    let (status, _) = doors::rest(
        &app,
        &org.institute_lead,
        command("service_catalog.show"),
        &json!({ "service": other }),
    )
    .await;
    assert_eq!(status, 404, "the private draft stays with its institution");
    let (_, mine) = doors::rest(&app, &org.institute_lead, command("service_catalog.ideas"), &json!({})).await;
    assert_eq!(names(&mine["ideas"]), ["Institutsidee"]);
    // Naming the persons keeps the stakeholder.
    let input = json!({ "service": id, "product_owner": org.lead.id, "experts": [] });
    let (status, after) = doors::rest(&app, &org.lead, command("service_catalog.parties.update"), &input).await;
    assert_eq!(status, 200, "{after}");
    assert!(
        after["parties"]
            .as_array()
            .unwrap()
            .iter()
            .any(|party| party["role"] == "stakeholder" && party["user_id"] == org.colleague.id),
        "{after}"
    );
    // Closed again: no more ideas.
    let input = json!({ "owner_unit_id": org.lending.id, "open": false });
    let (status, closed) = doors::rest(&app, &org.lead, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 200);
    assert_eq!(closed["intakes"], json!([]));
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Noch eine Idee").await;
    assert_eq!(status, 404);
}

#[laravel::test]
async fn an_idea_lists_readable_similar_services_never_a_hidden_one_req_slc_09_4_9960(app: Application) {
    let org = org().await;
    store(&app, &org.lead, &org.lending, "Fernleihe", "lokal").await;
    store(&app, &org.lead, &org.lending, "Kaffeeautomat", "lokal").await;
    store(
        &app,
        &org.institute_lead,
        &org.institute_team,
        "Fernleihe im Institut",
        "privat",
    )
    .await;
    open_intake(&app, &org).await;
    let (status, body) = submit(&app, &org.colleague, org.lending.id, "Fernleihe für Studierende").await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        names(&body["similar"]),
        ["Fernleihe"],
        "readable and similar, not the hidden one"
    );
    let (status, listed) = doors::rest(
        &app,
        &org.colleague,
        command("service_catalog.similar"),
        &json!({ "name": "fernleihe" }),
    )
    .await;
    assert_eq!(status, 200);
    let listed = names(&listed["services"]);
    assert!(listed.contains(&"Fernleihe".to_owned()), "{listed:?}");
    assert!(
        !listed.contains(&"Fernleihe im Institut".to_owned()),
        "never a hidden one"
    );
    assert!(!listed.contains(&"Kaffeeautomat".to_owned()));
    // The institute's lead reads their own service: the hint shows it to them.
    let (_, theirs) = doors::rest(
        &app,
        &org.institute_lead,
        command("service_catalog.similar"),
        &json!({ "name": "Fernleihe" }),
    )
    .await;
    assert!(
        names(&theirs["services"]).contains(&"Fernleihe im Institut".to_owned()),
        "{theirs}"
    );
}

#[laravel::test]
async fn only_a_manager_opens_an_intake_and_ideas_have_a_limit(app: Application) {
    let org = org().await;
    let input = json!({ "owner_unit_id": org.lending.id, "name": "Ideen", "open": true });
    let (status, _) = doors::rest(&app, &org.colleague, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 403, "a member of another team opens no intake");
    let input = json!({ "owner_unit_id": org.lending.id, "name": "  ", "open": true });
    let (status, _) = doors::rest(&app, &org.lead, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 422, "an intake needs a name");
    let input = json!({ "owner_unit_id": org.lending.id, "name": "a\u{7}b", "open": true });
    let (status, _) = doors::rest(&app, &org.lead, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 422, "no control characters");
    open_intake(&app, &org).await;
    let outsider = User::factory().create().await.unwrap();
    let (status, _) = submit(&app, &outsider, org.lending.id, "Von außen").await;
    assert_eq!(status, 403, "an account in no unit submits no idea");
    let (_, none) = doors::rest(&app, &outsider, command("service_catalog.intakes"), &json!({})).await;
    assert_eq!(none["intakes"], json!([]));
    for n in 0..app::bundles::service_catalog::ideas::MAX_OPEN_IDEAS {
        let (status, body) = submit(&app, &org.colleague, org.lending.id, &format!("Idee {n}")).await;
        assert_eq!(status, 201, "{body}");
    }
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Eine zu viel").await;
    assert_eq!(
        status,
        422,
        "at most {} waiting ideas",
        app::bundles::service_catalog::ideas::MAX_OPEN_IDEAS
    );
    let (status, _) = submit(&app, &org.lead, org.lending.id, "Vom Lead").await;
    assert_eq!(status, 201, "the limit is per person");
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

#[laravel::test]
async fn the_reads_answer_alike_on_both_doors(app: Application) {
    let org = org().await;
    store(&app, &org.lead, &org.lending, "Fernleihe", "lokal").await;
    open_intake(&app, &org).await;
    submit(&app, &org.colleague, org.lending.id, "Fernleihe digital").await;
    let (_, intakes) = both(&app, &org.colleague, "service_catalog.intakes", &json!({})).await;
    assert_eq!(intakes["intakes"].as_array().unwrap().len(), 1);
    let (_, ideas) = both(&app, &org.colleague, "service_catalog.ideas", &json!({})).await;
    assert_eq!(names(&ideas["ideas"]), ["Fernleihe digital"]);
    let (_, similar) = both(
        &app,
        &org.colleague,
        "service_catalog.similar",
        &json!({ "name": "Fernleihe" }),
    )
    .await;
    assert_eq!(names(&similar["services"]), ["Fernleihe", "Fernleihe digital"]);
    let (status, _) = doors::tool(
        &app,
        &org.colleague,
        command("service_catalog.ideas.submit"),
        &json!({ "owner_unit_id": org.lending.id, "name": "Per MCP", "short_description": "Eine Idee." }),
    )
    .await;
    assert_eq!(status, 201, "an idea also comes through the MCP door");
    let outsider = User::factory().create().await.unwrap();
    let (status, none) = both(
        &app,
        &outsider,
        "service_catalog.similar",
        &json!({ "name": "Fernleihe" }),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(none["services"], json!([]), "an account in no unit reads no service");
}

#[laravel::test]
async fn only_editors_see_a_stakeholder_they_would_not_see(app: Application) {
    let org = org().await;
    open_intake(&app, &org).await;
    let (_, body) = submit(&app, &org.institute_lead, org.lending.id, "Institutsidee").await;
    let id = body["idea"]["id"].as_u64().unwrap();
    let member = join(&org.lending).await;
    let stakeholders = |body: &Value| -> Vec<u64> {
        body["parties"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|party| party["role"] == "stakeholder")
            .map(|party| party["user_id"].as_u64().unwrap())
            .collect()
    };
    let (status, read) = doors::rest(
        &app,
        &member,
        command("service_catalog.parties"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(
        stakeholders(&read),
        Vec::<u64>::new(),
        "RCH-02 hides the institute's person"
    );
    let (_, edit) = doors::rest(
        &app,
        &org.lead,
        command("service_catalog.parties"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(
        stakeholders(&edit),
        [org.institute_lead.id],
        "the unit the idea went to sees who sent it"
    );
}

#[laravel::test]
async fn an_intake_takes_no_idea_once_its_unit_or_opener_cannot_carry_it(app: Application) {
    let org = org().await;
    open_intake(&app, &org).await;
    // The opener is disabled: they could not be product owner.
    let (lead, now) = (org.lead.id, laravel::now().timestamp());
    laravel::db::query!("UPDATE users SET disabled_at = {now} WHERE id = {lead}")
        .statement()
        .await
        .unwrap();
    let (_, listed) = doors::rest(&app, &org.colleague, command("service_catalog.intakes"), &json!({})).await;
    assert_eq!(listed["intakes"], json!([]));
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Idee").await;
    assert_eq!(status, 404);
    // Another manager reopens it and becomes product owner of new ideas.
    let manager = join(&org.lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, manager.id, org.lending.id)
        .await
        .unwrap();
    let input = json!({ "owner_unit_id": org.lending.id, "name": "Neue Ideen", "open": true });
    let (status, _) = doors::rest(&app, &manager, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 200);
    let (status, body) = submit(&app, &org.colleague, org.lending.id, "Idee").await;
    assert_eq!(status, 201, "{body}");
    let id = body["idea"]["id"].as_u64().unwrap();
    let (_, parties) = doors::rest(
        &app,
        &manager,
        command("service_catalog.parties"),
        &json!({ "service": id }),
    )
    .await;
    assert!(
        parties["parties"]
            .as_array()
            .unwrap()
            .iter()
            .any(|party| party["role"] == "product_owner" && party["user_id"] == manager.id),
        "{parties}"
    );
    // The unit no longer owns services: no idea, but it still closes.
    let kind_id = org.lending.kind_id;
    laravel::db::query!("UPDATE org_unit_kinds SET owns_services = FALSE WHERE id = {kind_id}")
        .statement()
        .await
        .unwrap();
    let (_, listed) = doors::rest(&app, &org.colleague, command("service_catalog.intakes"), &json!({})).await;
    assert_eq!(listed["intakes"], json!([]));
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Noch eine").await;
    assert_eq!(status, 404);
    let input = json!({ "owner_unit_id": org.lending.id, "open": false });
    let (status, body) = doors::rest(&app, &manager, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 200, "{body}");
    let input = json!({ "owner_unit_id": org.lending.id, "name": "Wieder", "open": true });
    let (status, _) = doors::rest(&app, &manager, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 422, "opening needs a unit that owns services");
    // Owning again, opened, and then the opener loses the right to manage.
    laravel::db::query!("UPDATE org_unit_kinds SET owns_services = TRUE WHERE id = {kind_id}")
        .statement()
        .await
        .unwrap();
    let input = json!({ "owner_unit_id": org.lending.id, "name": "Wieder", "open": true });
    let (status, _) = doors::rest(&app, &manager, command("service_catalog.intakes.set"), &input).await;
    assert_eq!(status, 200);
    let opener = manager.id;
    laravel::db::query!("DELETE FROM role_assignments WHERE user_id = {opener}")
        .statement()
        .await
        .unwrap();
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Ohne Product Owner").await;
    assert_eq!(
        status, 404,
        "an opener who no longer manages the unit cannot be product owner"
    );
}

#[laravel::test]
async fn the_limits_hold_also_for_parallel_ideas(app: Application) {
    use app::bundles::service_catalog::ideas::{MAX_OPEN_IDEAS, MAX_WAITING_PER_INTAKE};
    let org = org().await;
    open_intake(&app, &org).await;
    // Being stakeholder of drafts one did not submit does not count.
    for n in 0..MAX_OPEN_IDEAS {
        let id = store(&app, &org.lead, &org.lending, &format!("Entwurf {n}"), "privat").await;
        let (now, person) = (laravel::now().timestamp(), org.colleague.id);
        laravel::db::query!(
            "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
             VALUES ({id}, {person}, 'stakeholder', 0, {now}, {now})"
        )
        .statement()
        .await
        .unwrap();
    }
    for n in 0..MAX_OPEN_IDEAS - 1 {
        let (status, body) = submit(&app, &org.colleague, org.lending.id, &format!("Idee {n}")).await;
        assert_eq!(status, 201, "{body}");
    }
    let names: Vec<String> = (0..5).map(|n| format!("Zugleich {n}")).collect();
    let answers = app::testing::at_once(
        names
            .iter()
            .map(|name| submit(&app, &org.colleague, org.lending.id, name)),
    )
    .await;
    let mut statuses: Vec<u16> = answers.iter().map(|(status, _)| *status).collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 422, 422, 422, 422], "one more idea, at once or not");
    // An idea that left phase 1 frees its place.
    let (_, mine) = doors::rest(&app, &org.colleague, command("service_catalog.ideas"), &json!({})).await;
    let first = mine["ideas"][0]["id"].as_u64().unwrap();
    laravel::db::query!("UPDATE services SET phase = 'design' WHERE id = {first}")
        .statement()
        .await
        .unwrap();
    let (status, _) = submit(&app, &org.colleague, org.lending.id, "Wieder Platz").await;
    assert_eq!(status, 201);
    // The intake fills up; the team still creates drafts.
    let mut waiting = MAX_OPEN_IDEAS;
    while waiting < MAX_WAITING_PER_INTAKE {
        let person = join(&org.lending).await;
        for n in 0..MAX_OPEN_IDEAS.min(MAX_WAITING_PER_INTAKE - waiting) {
            let (status, body) = submit(&app, &person, org.lending.id, &format!("Idee {n}")).await;
            assert_eq!(status, 201, "{body}");
            waiting += 1;
        }
    }
    let late = join(&org.lending).await;
    let (status, _) = submit(&app, &late, org.lending.id, "Zu spät").await;
    assert_eq!(status, 422, "at most {MAX_WAITING_PER_INTAKE} waiting ideas per intake");
    store(&app, &org.lead, &org.lending, "Vom Team", "lokal").await;
}

/// The `sections` prop of `/portal` as `user` sees it.
async fn portal_sections(app: &Application, user: &User) -> Value {
    let response = app.get("/portal").acting_as(user).await;
    let page = response.assert_ok().assert_inertia();
    page.prop("sections").cloned().expect("the portal has sections")
}

#[laravel::test]
async fn the_portal_shows_the_ideas_while_the_catalog_is_on(app: Application) {
    let org = org().await;
    open_intake(&app, &org).await;
    submit(&app, &org.colleague, org.lending.id, "Fernleihe digital").await;
    let sections = portal_sections(&app, &org.colleague).await;
    assert_eq!(names(&sections["service_ideas"]["ideas"]), ["Fernleihe digital"]);
    assert_eq!(names(&sections["service_ideas"]["intakes"]), ["Ideen für die Ausleihe"]);
    app::registry::set_switch("service-catalog", 0, false).await.unwrap();
    let sections = portal_sections(&app, &org.colleague).await;
    assert!(sections.get("service_ideas").is_none(), "{sections}");
}

/// A read without input answers like every other read of the catalog: no
/// name, no similar service.
#[laravel::test]
async fn without_a_name_nothing_is_similar(app: Application) {
    let org = org().await;
    store(&app, &org.lead, &org.lending, "Fernleihe", "lokal").await;
    let (status, body) = doors::rest(&app, &org.colleague, command("service_catalog.similar"), &json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["services"], json!([]));
}
