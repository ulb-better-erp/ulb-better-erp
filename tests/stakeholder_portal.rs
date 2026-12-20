//! The stakeholder portal (#76; STK-02, STK-05) and the parties of a
//! requirement: a writer names stakeholders and a product owner, who find
//! the requirement on their page `/portal` with the stage of each section
//! and never a ticket, a board or a work item. The pure rules are tested
//! in the crates' own tests.

mod doors;

use app::bundles::gitlab_sync::models::{GitLabEnvironment, GitLabMergeRequest, WorkItem};
use app::identity::account::AccountKind;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{self, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

/// Project of the team's work items.
const PROJECT: u64 = 601;
const PORTAL: &str = "stakeholder_portal.requirements";
const PARTIES: &str = "stakeholder_portal.parties";
const NAME: &str = "stakeholder_portal.parties.update";

/// A department with a team and its space; the team's lead (writes
/// requirements), a member of the team without a role, an account of kind
/// stakeholder in no unit at all, and a work item of the team.
struct Org {
    /// A member of an isolated institute: sees neither the team's space
    /// nor its persons; only the organisation's lead sees them.
    neighbour: User,
    /// Lead of the whole organisation.
    top: User,
    /// Lead of the department above the team: writes the team's
    /// requirements, but the team's lead does not see them as a person.
    above: User,
    lead: User,
    member: User,
    stakeholder: User,
    space: Space,
    item: WorkItem,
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

async fn org() -> laravel::Result<Org> {
    let root = unit(None, &kind("directorate", false).await?, "Organisation").await?;
    let department = unit(Some(&root), &kind("department", false).await?, "Department").await?;
    let team_kind = kind("team", false).await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let lead = join(&team).await?;
    let not_root_only = |entry: &app::roles::PermissionEntry| !entry.root_only;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, lead.id, team.id).await?;
    let above = join(&department).await?;
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institute").await?;
    let other = unit(Some(&institute), &team_kind, "Institute team").await?;
    let top = join(&root).await?;
    app::roles::give_root_role(app::roles::LEAD, |_| true, top.id, root.id).await?;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, above.id, department.id).await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await?;
    let item = create!(WorkItem {
        org_unit_id: team.id,
        gitlab_project_id: PROJECT,
        gitlab_issue_id: Some(71_007),
        gitlab_iid: Some(7),
        title: "Export als RIS",
        state: "opened",
        web_url: Some(format!("https://git.example.test/projects/{PROJECT}/-/issues/7")),
        sync_state: "synced"
    })
    .await?;
    Ok(Org {
        neighbour: join(&other).await?,
        top,
        above,
        member: join(&team).await?,
        stakeholder: User::factory().of_kind(AccountKind::Stakeholder).create().await?,
        lead,
        space,
        item,
    })
}

async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    doors::rest(app, user, command, input).await
}

fn sections() -> Value {
    json!([
        { "key": "1", "heading": "Ziel", "text": "Gemerkte Titel lassen sich exportieren." },
        { "key": "2", "heading": "Formate", "text": "RIS und BibTeX." }
    ])
}

/// A requirement of the team's space, written by its lead.
async fn requirement(app: &Application, org: &Org, title: &str) -> u64 {
    let input = json!({ "space_id": org.space.id, "title": title, "sections": sections() });
    let (status, created) = call(app, &org.lead, "requirements.store", &input).await;
    assert_eq!(status, 201, "{created}");
    created["id"].as_u64().unwrap_or_default()
}

/// A requirement the stakeholder submitted through the space's intake.
async fn submitted(app: &Application, org: &Org, title: &str) -> u64 {
    let input = json!({ "space_id": org.space.id, "name": "Anforderungen an Discovery", "open": true });
    let (status, intake) = call(app, &org.lead, "requirements.intake.update", &input).await;
    assert_eq!(status, 200, "{intake}");
    let input = json!({ "intake_id": intake["id"], "title": title, "sections": sections() });
    let (status, created) = call(app, &org.stakeholder, "requirements.submit", &input).await;
    assert_eq!(status, 201, "{created}");
    created["id"].as_u64().unwrap_or_default()
}

async fn name(app: &Application, user: &User, id: u64, stakeholders: &[u64], owner: Option<u64>) -> (u16, Value) {
    let input = json!({ "requirement_id": id, "stakeholders": stakeholders, "product_owner": owner });
    call(app, user, NAME, &input).await
}

async fn portal(app: &Application, user: &User) -> Value {
    let (status, page) = call(app, user, PORTAL, &json!({})).await;
    assert_eq!(status, 200, "{page}");
    page
}

/// The titles on a portal answer, in order.
fn titles(page: &Value) -> Vec<String> {
    page.as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| entry["title"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Section 1 of `id` leads to the team's work item, with a merge request
/// on a running review app: the team sees the work item, the portal only
/// the stage and the place.
async fn built(app: &Application, org: &Org, id: u64) -> laravel::Result<()> {
    app::bundles::requirements::release(id).await?;
    let input = json!({ "requirement_id": id, "section": "1", "work_item_id": org.item.id });
    assert_eq!(call(app, &org.lead, "requirements.chain.link", &input).await.0, 201);
    create!(GitLabMergeRequest {
        work_item_id: org.item.id,
        project_id: PROJECT,
        merge_request_id: 81_006,
        iid: 6,
        title: "Export RIS",
        state: "opened",
        source_branch: "ris",
        web_url: format!("https://git.example.test/projects/{PROJECT}/-/merge_requests/6"),
        pipeline_id: None,
        pipeline_status: None,
        pipeline_web_url: None
    })
    .await?;
    create!(GitLabEnvironment {
        project_id: PROJECT,
        environment_id: 1,
        name: "review/ris",
        state: "available",
        tier: Some("development".to_owned()),
        external_url: Some("https://ris.example.test".to_owned())
    })
    .await?;
    Ok(())
}

/// Every key and every string in `value`, flattened.
fn words(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                into.push(key.clone());
                words(inner, into);
            }
        }
        Value::Array(list) => list.iter().for_each(|inner| words(inner, into)),
        Value::String(text) => into.push(text.clone()),
        _ => {}
    }
}

// STK-02 ---------------------------------------------------------------------

#[laravel::test]
async fn a_stakeholder_finds_their_own_requirements_on_their_page_req_stk_02_1_5c76(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let own = submitted(&app, &org, "Fernleihe anzeigen").await;
    let named = requirement(&app, &org, "Merkliste exportieren").await;
    requirement(&app, &org, "Interne Statistik").await;
    assert_eq!(name(&app, &org.lead, named, &[org.stakeholder.id], None).await.0, 200);
    app::bundles::requirements::release(own).await?;

    let page = portal(&app, &org.stakeholder).await;
    // Newest change first: the release of the submitted one came last.
    assert_eq!(titles(&page), ["Fernleihe anzeigen", "Merkliste exportieren"], "{page}");
    assert_eq!(page[0]["why"], json!(["Von Ihnen eingereicht"]));
    assert_eq!(page[1]["why"], json!(["Sie sind Stakeholder"]));
    assert_eq!(page[1]["ref"], format!("REQ-{named}"));
    assert_eq!(page[1]["url"], format!("/requirements/{named}"));
    let stages: Vec<&Value> = page[0]["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| &s["stage"])
        .collect();
    assert_eq!(stages, [&json!("Freigegeben"), &json!("Freigegeben")]);
    assert_eq!(page[1]["sections"][0]["stage"], "Eingereicht");
    assert_eq!(page[1]["sections"][1]["heading"], "Formate");
    // The page shows the same list.
    app.get("/portal")
        .acting_as(&org.stakeholder)
        .await
        .assert_ok()
        .assert_inertia()
        .component("portal/Index")
        .equals("requirements", page);
    // A named stakeholder reads the requirement itself, like a submitter.
    let (status, shown) = call(
        &app,
        &org.stakeholder,
        "requirements.show",
        &json!({ "requirement_id": named }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["sees_space"], false);
    // Named no longer: off the page, and the requirement reads as missing.
    assert_eq!(name(&app, &org.lead, named, &[], None).await.0, 200);
    assert_eq!(titles(&portal(&app, &org.stakeholder).await), ["Fernleihe anzeigen"]);
    let (status, _) = call(
        &app,
        &org.stakeholder,
        "requirements.show",
        &json!({ "requirement_id": named }),
    )
    .await;
    assert_eq!(status, 404);
    Ok(())
}

#[laravel::test]
async fn the_stakeholder_page_shows_no_ticket_board_or_work_item_req_stk_02_2_9032(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org, "Merkliste exportieren").await;
    built(&app, &org, id).await?;
    // The team sees the work item in the chain ...
    let (_, chain) = call(
        &app,
        &org.member,
        "requirements.chain",
        &json!({ "requirement_id": id }),
    )
    .await;
    assert_eq!(
        chain["sections"][0]["items"][0]["id"],
        format!("WI-{}", org.item.id),
        "{chain}"
    );
    // ... the stakeholder's page only the stage and where to see it.
    let page = portal(&app, &org.stakeholder).await;
    assert_eq!(page[0]["sections"][0]["stage"], "Auf Test", "{page}");
    assert_eq!(
        page[0]["sections"][0]["environment"],
        json!({ "name": "review/ris", "url": "https://ris.example.test" })
    );
    let mut seen = Vec::new();
    words(&page, &mut seen);
    let allowed = [
        "id",
        "ref",
        "title",
        "url",
        "why",
        "sections",
        "key",
        "heading",
        "stage",
        "environment",
        "name",
    ];
    for word in &seen {
        assert!(!word.contains("WI-"), "a work item on the page: {word}");
        assert!(
            !word.contains("Export als RIS"),
            "a work item's title on the page: {word}"
        );
        assert!(!word.contains("merge_requests"), "a merge request on the page: {word}");
        assert!(!word.to_lowercase().contains("ticket"), "a ticket on the page: {word}");
        assert!(!word.to_lowercase().contains("board"), "a board on the page: {word}");
    }
    let mut keys = Vec::new();
    collect_keys(&page, &mut keys);
    for key in keys {
        assert!(
            allowed.contains(&key.as_str()),
            "an unexpected field on the page: {key}"
        );
    }
    Ok(())
}

/// Every key in `value`.
fn collect_keys(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                into.push(key.clone());
                collect_keys(inner, into);
            }
        }
        Value::Array(list) => list.iter().for_each(|inner| collect_keys(inner, into)),
        _ => {}
    }
}

#[laravel::test]
async fn a_stakeholder_account_cannot_open_the_teams_boards_tickets_or_work_items_req_stk_02_3_da87(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org, "Merkliste exportieren").await;
    built(&app, &org, id).await?;
    let item = json!({ "item_id": org.item.id });
    let space = json!({ "space_id": org.space.id });
    let reads = [
        ("gitlab_sync.items.show", item.clone()),
        ("gitlab_sync.items.delivery", item.clone()),
        ("board.show", space.clone()),
        ("tickets.list", space.clone()),
    ];
    for (name, input) in &reads {
        let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
        // The team reads them ...
        let (status, body) = doors::rest(&app, &org.member, command, input).await;
        assert_eq!(status, 200, "{name} for the team: {body}");
        // ... the stakeholder through neither door, as if they did not exist.
        for door in 0..2 {
            let (status, body) = if door == 0 {
                doors::rest(&app, &org.stakeholder, command, input).await
            } else {
                doors::tool(&app, &org.stakeholder, command, input).await
            };
            assert_eq!(status, 404, "{name} through door {door}: {body}");
        }
    }
    for path in [
        format!("/work-items/{}", org.item.id),
        format!("/board/spaces/{}", org.space.id),
        format!("/tickets/spaces/{}", org.space.id),
    ] {
        let status = app.get(&path).acting_as(&org.stakeholder).await.status().as_u16();
        assert_eq!(status, 404, "{path}");
    }
    // Their own requirement stays theirs.
    assert_eq!(titles(&portal(&app, &org.stakeholder).await), ["Merkliste exportieren"]);
    Ok(())
}

// STK-05 ---------------------------------------------------------------------

#[laravel::test]
async fn a_product_owner_finds_the_requirement_on_the_same_page_without_its_work_items_req_stk_05_1_4ebc(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org, "Merkliste exportieren").await;
    built(&app, &org, id).await?;
    // The member sees the space and its work items; named product owner,
    // their page shows the requirement as a stakeholder's does.
    assert_eq!(name(&app, &org.lead, id, &[], Some(org.member.id)).await.0, 200);
    let page = portal(&app, &org.member).await;
    assert_eq!(titles(&page), ["Merkliste exportieren"], "{page}");
    assert_eq!(page[0]["why"], json!(["Sie sind Product Owner"]));
    assert_eq!(page[0]["sections"][0]["stage"], "Auf Test");
    let mut seen = Vec::new();
    words(&page, &mut seen);
    assert!(
        !seen.iter().any(|word| word.contains("WI-") || word == "items"),
        "{page}"
    );
    // Product owner and stakeholder at once: both reasons.
    assert_eq!(
        name(&app, &org.lead, id, &[org.member.id], Some(org.member.id)).await.0,
        200
    );
    let page = portal(&app, &org.member).await;
    assert_eq!(
        page[0]["why"],
        json!(["Sie sind Stakeholder", "Sie sind Product Owner"])
    );
    Ok(())
}

// Parties --------------------------------------------------------------------

#[laravel::test]
async fn only_writers_name_parties_and_only_persons_they_may_name(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org, "Merkliste exportieren").await;
    // A member without the write right, and an outsider who cannot see it.
    assert_eq!(name(&app, &org.member, id, &[org.member.id], None).await.0, 403);
    assert_eq!(
        name(&app, &org.stakeholder, id, &[org.stakeholder.id], None).await.0,
        404
    );
    // An account the lead neither sees nor knows from the space's intake
    // is refused like an unknown one.
    let (status, body) = name(&app, &org.lead, id, &[org.stakeholder.id], None).await;
    assert_eq!(status, 422, "{body}");
    let (status, body) = name(&app, &org.lead, id, &[], Some(999_999)).await;
    assert_eq!(status, 422, "{body}");
    // Once they submitted to the space, the team knows them.
    submitted(&app, &org, "Fernleihe anzeigen").await;
    let (status, parties) = name(&app, &org.lead, id, &[org.stakeholder.id], Some(org.member.id)).await;
    assert_eq!(status, 200, "{parties}");
    assert_eq!(
        parties["parties"],
        json!([
            { "user_id": org.stakeholder.id, "name": org.stakeholder.name, "role": "stakeholder" },
            { "user_id": org.member.id, "name": org.member.name, "role": "product_owner" },
        ])
    );
    assert_eq!(parties["may_write"], true);
    let choices: Vec<u64> = parties["choices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|choice| choice["id"].as_u64())
        .collect();
    assert!(
        choices.contains(&org.stakeholder.id) && choices.contains(&org.member.id),
        "{parties}"
    );
    // Named twice, or too many: refused, and nothing changed.
    let (status, _) = name(&app, &org.lead, id, &[org.member.id, org.member.id], None).await;
    assert_eq!(status, 422);
    let many: Vec<u64> = (0..21).map(|n| org.member.id + n).collect();
    let (status, _) = name(&app, &org.lead, id, &many, None).await;
    assert_eq!(status, 422);
    // The team reads the parties without choices; the stakeholder not at all.
    let (status, read) = call(&app, &org.member, PARTIES, &json!({ "requirement_id": id })).await;
    assert_eq!(status, 200);
    assert_eq!(read["parties"], parties["parties"]);
    assert_eq!(
        (read["may_write"].clone(), read["choices"].clone()),
        (json!(false), json!([]))
    );
    let (status, _) = call(&app, &org.stakeholder, PARTIES, &json!({ "requirement_id": id })).await;
    assert_eq!(status, 404);
    Ok(())
}

#[laravel::test]
async fn a_named_party_reads_stages_but_never_the_work_items(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    submitted(&app, &org, "Fernleihe anzeigen").await;
    let id = requirement(&app, &org, "Merkliste exportieren").await;
    built(&app, &org, id).await?;
    assert_eq!(name(&app, &org.lead, id, &[org.stakeholder.id], None).await.0, 200);
    let (status, chain) = call(
        &app,
        &org.stakeholder,
        "requirements.chain",
        &json!({ "requirement_id": id }),
    )
    .await;
    assert_eq!(status, 200, "{chain}");
    assert_eq!(chain["sections"][0]["stage_label"], "Auf Test");
    assert_eq!(chain["sections"][0]["items"], json!([]));
    assert_eq!(chain["may_write"], false);
    // Their list of requirements holds it.
    let (_, list) = call(&app, &org.stakeholder, "requirements.index", &json!({})).await;
    let titles: Vec<&Value> = list["requirements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| &row["title"])
        .collect();
    assert!(titles.contains(&&json!("Merkliste exportieren")), "{list}");
    Ok(())
}

#[laravel::test]
async fn every_portal_and_party_command_answers_alike_through_rest_and_mcp(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    submitted(&app, &org, "Fernleihe anzeigen").await;
    let id = requirement(&app, &org, "Merkliste exportieren").await;
    let calls = [
        (
            &org.lead,
            NAME,
            json!({ "requirement_id": id, "stakeholders": [org.stakeholder.id] }),
        ),
        (&org.lead, PARTIES, json!({ "requirement_id": id })),
        (&org.member, PARTIES, json!({ "requirement_id": id })),
        (&org.stakeholder, PARTIES, json!({ "requirement_id": id })),
        (&org.member, NAME, json!({ "requirement_id": id, "stakeholders": [] })),
        (&org.stakeholder, PORTAL, json!({})),
        (&org.member, PORTAL, json!({})),
    ];
    for (user, name, input) in &calls {
        let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
        let rest = doors::rest(&app, user, command, input).await;
        let tool = doors::tool(&app, user, command, input).await;
        assert_eq!(rest.0, tool.0, "{name}: {rest:?} vs {tool:?}");
        if rest.0 == 200 {
            assert_eq!(rest.1, tool.1, "{name}");
        } else {
            assert_eq!(rest.1["message"], tool.1["message"], "{name}");
        }
    }
    let names: Vec<&str> = registry::commands()
        .into_iter()
        .filter(|command| command.bundle == "stakeholder-portal")
        .map(|command| command.name)
        .collect();
    for name in names {
        assert!(
            calls.iter().any(|(_, called, _)| *called == name),
            "{name} is not called through both doors"
        );
    }
    Ok(())
}

#[laravel::test]
async fn the_switch_of_a_space_takes_its_requirements_off_the_page(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    submitted(&app, &org, "Fernleihe anzeigen").await;
    assert_eq!(titles(&portal(&app, &org.stakeholder).await), ["Fernleihe anzeigen"]);
    set_switch("stakeholder-portal", org.space.id, false).await?;
    assert_eq!(portal(&app, &org.stakeholder).await, json!([]));
    // The instance switch closes the page and the command.
    set_switch("stakeholder-portal", 0, false).await?;
    let (status, _) = call(&app, &org.stakeholder, PORTAL, &json!({})).await;
    assert_eq!(status, 403);
    let status = app.get("/portal").acting_as(&org.stakeholder).await.status().as_u16();
    assert_ne!(status, 200);
    Ok(())
}

#[laravel::test]
async fn parties_are_named_only_to_who_sees_them(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    submitted(&app, &org, "Fernleihe anzeigen").await;
    let id = requirement(&app, &org, "Merkliste exportieren").await;
    // The department's lead names themself product owner.
    let (status, named) = name(&app, &org.above, id, &[org.stakeholder.id], Some(org.above.id)).await;
    assert_eq!(status, 200, "{named}");
    assert_eq!(named["parties"].as_array().map(Vec::len), Some(2), "{named}");
    // The team does not see the level above as persons (RCH-02): the
    // product owner is left out, with name and account.
    for viewer in [&org.lead, &org.member] {
        let (status, read) = call(&app, viewer, PARTIES, &json!({ "requirement_id": id })).await;
        assert_eq!(status, 200);
        assert_eq!(
            read["parties"],
            json!([{ "user_id": org.stakeholder.id, "name": org.stakeholder.name, "role": "stakeholder" }])
        );
        assert!(!read.to_string().contains(&org.above.name), "{read}");
        let choices: Vec<&Value> = read["choices"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| &c["id"])
            .collect();
        assert!(!choices.contains(&&json!(org.above.id)), "{read}");
    }
    // The team's lead names other stakeholders: the hidden product owner
    // stays, the stakeholders are replaced.
    let (status, _) = name(&app, &org.lead, id, &[], None).await;
    assert_eq!(status, 200);
    let (_, read) = call(&app, &org.above, PARTIES, &json!({ "requirement_id": id })).await;
    assert_eq!(
        read["parties"],
        json!([{ "user_id": org.above.id, "name": org.above.name, "role": "product_owner" }])
    );
    // A product owner the lead names replaces the hidden one.
    let (status, _) = name(&app, &org.lead, id, &[], Some(org.member.id)).await;
    assert_eq!(status, 200);
    let (_, read) = call(&app, &org.above, PARTIES, &json!({ "requirement_id": id })).await;
    let owners: Vec<&Value> = read["parties"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| &p["user_id"])
        .collect();
    assert_eq!(owners, [&json!(org.member.id)], "{read}");
    Ok(())
}

#[laravel::test]
async fn a_party_reads_only_the_requirements_it_is_named_on(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let named = requirement(&app, &org, "Merkliste exportieren").await;
    let other = requirement(&app, &org, "Interne Statistik").await;
    let show = |id: u64| json!({ "requirement_id": id });
    assert_eq!(
        call(&app, &org.neighbour, "requirements.show", &show(named)).await.0,
        404,
        "the space is not theirs"
    );
    assert_eq!(
        name(&app, &org.lead, named, &[org.neighbour.id], None).await.0,
        422,
        "the team does not see them"
    );
    let (status, body) = name(&app, &org.top, named, &[org.neighbour.id], None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        call(&app, &org.neighbour, "requirements.show", &show(named)).await.0,
        200
    );
    assert_eq!(
        call(&app, &org.neighbour, "requirements.show", &show(other)).await.0,
        404
    );
    // Their list names it by the space the team involved them from, also
    // beside a space of their own.
    let own = OrgUnitMember::query()
        .filter(OrgUnitMember::user_id.eq(org.neighbour.id))
        .first()
        .await?
        .or_abort(500)?;
    create!(Space {
        team_id: own.org_unit_id,
        name: "Institut",
        class: "V2"
    })
    .await?;
    let (_, list) = call(&app, &org.neighbour, "requirements.index", &json!({})).await;
    let rows: Vec<(&Value, &Value)> = list["requirements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| (&row["title"], &row["space"]["name"]))
        .collect();
    assert_eq!(rows, [(&json!("Merkliste exportieren"), &json!("Discovery"))], "{list}");
    Ok(())
}

/// A named party loses a requirement whose team is flagged "möglicherweise
/// V4" (#600): not listed, and read like one that does not exist; their own
/// submission stays theirs.
#[laravel::test]
async fn a_named_party_loses_the_requirements_of_a_flagged_team(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    submitted(&app, &org, "Fernleihe anzeigen").await;
    let id = requirement(&app, &org, "Merkliste exportieren").await;
    let named = name(&app, &org.lead, id, &[org.stakeholder.id], None).await;
    assert_eq!(named.0, 200, "{}", named.1);
    let flagged = app
        .post("/api/v4-flags")
        .acting_as(&org.lead)
        .header("accept", "application/json")
        .json(json!({ "reference": format!("ORG-{}", org.space.team_id) }))
        .await;
    assert_eq!(flagged.status().as_u16(), 201, "{}", flagged.text());
    let (status, list) = call(&app, &org.stakeholder, "requirements.index", &json!({})).await;
    assert_eq!(status, 200, "{list}");
    // Only their own submission stays, under the intake's name (#74).
    let titles: Vec<&Value> = list["requirements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| &row["title"])
        .collect();
    assert_eq!(titles, [&json!("Fernleihe anzeigen")], "{list}");
    for command in ["requirements.chain", "requirements.show"] {
        let hidden = call(&app, &org.stakeholder, command, &json!({ "requirement_id": id })).await;
        let absent = call(
            &app,
            &org.stakeholder,
            command,
            &json!({ "requirement_id": 999_999_999 }),
        )
        .await;
        assert_eq!(hidden, absent, "{command}");
    }
    Ok(())
}
