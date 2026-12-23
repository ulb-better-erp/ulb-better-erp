//! The chain of a requirement (#73; ANF-02, ANF-03): sections link work
//! items, whose merge requests and environments come from gitlab-sync; each
//! section has a stage in plain text, and a new stage sends feedback to the
//! requirement's readers without anyone sending it. The pure stage rules
//! are tested in `crates/bundles/requirements/src/chain_tests.rs`.

mod doors;

use app::bundles::gitlab_sync::models::{GitLabEnvironment, GitLabMergeRequest, WorkItem};
use app::bundles::requirements::chain::RefreshStages;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{self, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::events::{Actor, NewEvent, PLATFORM};

/// Project of the team's work items.
const PROJECT: u64 = 501;

/// A department with a team and its space; the team's lead (writes
/// requirements), a member of the team without a role, a member of an
/// isolated institute (submits from outside) and a work item of each team.
struct Org {
    lead: User,
    member: User,
    stranger: User,
    space: Space,
    item: WorkItem,
    hidden_item: WorkItem,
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

async fn work_item(unit: &OrgUnit, project: u64, iid: u64, title: &str) -> laravel::Result<WorkItem> {
    create!(WorkItem {
        org_unit_id: unit.id,
        gitlab_project_id: project,
        gitlab_issue_id: Some(70_000 + iid),
        gitlab_iid: Some(iid),
        title: title,
        state: "opened",
        web_url: Some(format!("https://git.example.test/projects/{project}/-/issues/{iid}")),
        sync_state: "synced"
    })
    .await
}

async fn org() -> laravel::Result<Org> {
    let team_kind = kind("team", false).await?;
    let root = unit(None, &kind("directorate", false).await?, "Organisation").await?;
    let department = unit(Some(&root), &kind("department", false).await?, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institute").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institute team").await?;
    let lead = join(&team).await?;
    let not_root_only = |entry: &app::roles::PermissionEntry| !entry.root_only;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, lead.id, team.id).await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await?;
    Ok(Org {
        member: join(&team).await?,
        stranger: join(&institute_team).await?,
        lead,
        space,
        item: work_item(&team, PROJECT, 7, "Export als RIS").await?,
        hidden_item: work_item(&institute_team, 909, 3, "Interne Aufgabe").await?,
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
async fn requirement(app: &Application, org: &Org) -> Value {
    let input = json!({ "space_id": org.space.id, "title": "Merkliste exportieren", "sections": sections() });
    let (status, created) = call(app, &org.lead, "requirements.store", &input).await;
    assert_eq!(status, 201, "{created}");
    created["id"].clone()
}

/// A requirement the stranger submitted through the space's intake.
async fn submitted(app: &Application, org: &Org) -> Value {
    let input = json!({ "space_id": org.space.id, "name": "Anforderungen an Discovery", "open": true });
    let (status, intake) = call(app, &org.lead, "requirements.intake.update", &input).await;
    assert_eq!(status, 200, "{intake}");
    let input = json!({ "intake_id": intake["id"], "title": "Merkliste exportieren", "sections": sections() });
    let (status, created) = call(app, &org.stranger, "requirements.submit", &input).await;
    assert_eq!(status, 201, "{created}");
    created["id"].clone()
}

async fn chain(app: &Application, user: &User, id: &Value) -> (u16, Value) {
    call(app, user, "requirements.chain", &json!({ "requirement_id": id })).await
}

async fn link(app: &Application, user: &User, id: &Value, section: &str, item: u64) -> (u16, Value) {
    let input = json!({ "requirement_id": id, "section": section, "work_item_id": item });
    call(app, user, "requirements.chain.link", &input).await
}

async fn release(id: &Value) -> laravel::Result<()> {
    app::bundles::requirements::release(id.as_u64().or_abort(500)?).await
}

async fn merge_request(item: &WorkItem, iid: u64, state: &str, branch: &str) -> laravel::Result<()> {
    create!(GitLabMergeRequest {
        work_item_id: item.id,
        project_id: item.gitlab_project_id,
        merge_request_id: 80_000 + iid,
        iid: iid,
        title: format!("Export {iid}"),
        state: state,
        source_branch: branch,
        web_url: format!(
            "https://git.example.test/projects/{}/-/merge_requests/{iid}",
            item.gitlab_project_id
        ),
        pipeline_id: None,
        pipeline_status: None,
        pipeline_web_url: None
    })
    .await?;
    Ok(())
}

async fn environment(project: u64, id: u64, name: &str, tier: &str) -> laravel::Result<()> {
    environment_in(project, id, name, tier, "available").await
}

async fn environment_in(project: u64, id: u64, name: &str, tier: &str, state: &str) -> laravel::Result<()> {
    create!(GitLabEnvironment {
        project_id: project,
        environment_id: id,
        name: name,
        state: state,
        tier: Some(tier.to_owned()),
        external_url: Some(format!("https://{id}.example.test"))
    })
    .await?;
    Ok(())
}

fn section<'a>(chain: &'a Value, key: &str) -> &'a Value {
    chain["sections"]
        .as_array()
        .and_then(|sections| sections.iter().find(|section| section["key"] == key))
        .unwrap_or_else(|| panic!("no section {key} in {chain}"))
}

/// The stage label of every section, in order.
fn stages(chain: &Value) -> Vec<String> {
    chain["sections"]
        .as_array()
        .map(|sections| {
            sections
                .iter()
                .map(|section| section["stage_label"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

// ANF-02 ---------------------------------------------------------------------

#[laravel::test]
async fn a_section_leads_to_its_work_items_merge_requests_and_environments_req_anf_02_1_9a8e(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    merge_request(&org.item, 12, "opened", "export-ris").await?;
    environment(PROJECT, 1, "production", "production").await?;
    let (status, linked) = link(&app, &org.lead, &id, "2", org.item.id).await;
    assert_eq!(status, 201, "{linked}");
    let (status, seen) = chain(&app, &org.member, &id).await;
    assert_eq!(status, 200, "{seen}");
    assert_eq!(section(&seen, "1")["items"], json!([]));
    let items = &section(&seen, "2")["items"];
    assert_eq!(items[0]["id"], format!("WI-{}", org.item.id));
    assert_eq!(items[0]["title"], "Export als RIS");
    assert_eq!(items[0]["delivery"]["merge_requests"][0]["iid"], 12);
    assert_eq!(items[0]["delivery"]["environments"][0]["name"], "production");
    // A second link of the same pair changes nothing.
    let (status, again) = link(&app, &org.lead, &id, "2", org.item.id).await;
    assert_eq!(
        (status, &again["sections"][1]["items"].as_array().map(Vec::len)),
        (201, &Some(1))
    );
    // Only who writes the requirement links, only work items they see, only
    // to sections of the newest version.
    assert_eq!(link(&app, &org.member, &id, "1", org.item.id).await.0, 403);
    assert_eq!(link(&app, &org.lead, &id, "1", org.hidden_item.id).await.0, 404);
    assert_eq!(link(&app, &org.lead, &id, "1", u64::from(u32::MAX)).await.0, 404);
    let (status, refused) = link(&app, &org.lead, &id, "9", org.item.id).await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(chain(&app, &org.stranger, &id).await.0, 404);
    // Unlinking takes the work item off the section.
    let unlink = json!({ "requirement_id": id, "link_id": items[0]["link_id"] });
    assert_eq!(
        call(&app, &org.member, "requirements.chain.unlink", &unlink).await.0,
        403
    );
    let (status, after) = call(&app, &org.lead, "requirements.chain.unlink", &unlink).await;
    assert_eq!((status, &section(&after, "2")["items"]), (200, &json!([])));
    assert_eq!(call(&app, &org.lead, "requirements.chain.unlink", &unlink).await.0, 404);
    Ok(())
}

#[laravel::test]
async fn the_chain_shows_every_environment_of_the_repository_also_short_lived_ones_req_anf_02_2_c2d9(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    merge_request(&org.item, 4, "opened", "filter").await?;
    environment(PROJECT, 1, "production", "production").await?;
    environment(PROJECT, 2, "staging", "staging").await?;
    environment(PROJECT, 3, "review/filter", "development").await?;
    // Another repository's environments are not this work item's.
    environment(909, 4, "elsewhere", "production").await?;
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 201);
    let (_, seen) = chain(&app, &org.member, &id).await;
    let delivery = &section(&seen, "1")["items"][0]["delivery"];
    let names: Vec<&str> = delivery["environments"]
        .as_array()
        .or_abort(500)?
        .iter()
        .filter_map(|environment| environment["name"].as_str())
        .collect();
    assert_eq!(names, ["production", "review/filter", "staging"]);
    assert_eq!(delivery["environments"][1]["review_app_of"], 4, "{delivery}");
    assert_eq!(delivery["merge_requests"][0]["review_app"], "review/filter");
    Ok(())
}

// ANF-01 ---------------------------------------------------------------------

#[laravel::test]
async fn a_section_keeps_its_trace_across_versions_req_anf_01_3_013f(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 201);
    // The next version changes section 2 and adds 3: the trace stays with the key.
    let next = json!([
        { "key": "1", "heading": "Ziel", "text": "Gemerkte Titel lassen sich exportieren." },
        { "key": "2", "heading": "Formate", "text": "RIS, BibTeX und CSL-JSON." },
        { "key": "3", "heading": "Umlaute", "text": "Bleiben erhalten." }
    ]);
    let input = json!({ "requirement_id": id, "base_version": 1, "title": "Merkliste exportieren", "sections": next });
    let (status, saved) = call(&app, &org.lead, "requirements.update", &input).await;
    assert_eq!(status, 200, "{saved}");
    let (_, traced) = chain(&app, &org.member, &id).await;
    let keys: Vec<&str> = traced["sections"]
        .as_array()
        .or_abort(500)?
        .iter()
        .filter_map(|section| section["key"].as_str())
        .collect();
    assert_eq!(keys, ["1", "2", "3"]);
    assert_eq!(section(&traced, "2")["items"][0]["id"], format!("WI-{}", org.item.id));
    assert_eq!(section(&traced, "3")["items"], json!([]));
    // A version without the section drops it from the chain, and it takes no new link.
    let fewer = json!([{ "key": "1", "heading": "Ziel", "text": "Nur noch das Ziel." }]);
    let input = json!({ "requirement_id": id, "base_version": 2, "title": "Merkliste exportieren", "sections": fewer });
    assert_eq!(call(&app, &org.lead, "requirements.update", &input).await.0, 200);
    let (_, shorter) = chain(&app, &org.member, &id).await;
    assert_eq!(shorter["sections"].as_array().map(Vec::len), Some(1), "{shorter}");
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 422);
    Ok(())
}

// ANF-03 ---------------------------------------------------------------------

/// Moves `item` on a board from column `from` (`None`: placed on it) to
/// `to`, as the board records it.
async fn moved(user: &User, item: &WorkItem, from: Option<&str>, to: &str) -> laravel::Result<()> {
    app::bundles::gitlab_sync::items::append(NewEvent {
        artifact: app::bundles::gitlab_sync::items::ref_id(item.id)?,
        actor: Actor::Account(user.id),
        action: "moved".to_owned(),
        source: PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        before: from.map(|from| json!({ "title": item.title, "state": item.state, "column": from })),
        after: Some(json!({ "title": item.title, "state": item.state, "column": to })),
        scope: None,
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn progress_shows_also_when_a_step_was_set_by_hand_req_anf_03_1_ed6f(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 201);
    let (_, before) = chain(&app, &org.stranger, &id).await;
    assert_eq!(stages(&before), ["Eingereicht", "Eingereicht"]);
    release(&id).await?;
    let (_, released) = chain(&app, &org.stranger, &id).await;
    assert_eq!(stages(&released), ["Freigegeben", "Freigegeben"]);
    // Placed on the board: nothing started yet. Moved on by hand: started,
    // with no merge request in GitLab.
    moved(&org.lead, &org.item, None, "Offen").await?;
    assert_eq!(stages(&chain(&app, &org.stranger, &id).await.1)[0], "Freigegeben");
    moved(&org.lead, &org.item, Some("Offen"), "In Arbeit").await?;
    assert_eq!(
        stages(&chain(&app, &org.stranger, &id).await.1),
        ["In Umsetzung", "Stand unvollständig"]
    );
    // Closed by hand: live, without a merge or a deployment.
    let mut item = WorkItem::find(org.item.id).await?.or_abort(500)?;
    laravel::model::update!(item { state: "closed" }).await?;
    let (status, live) = chain(&app, &org.stranger, &id).await;
    assert_eq!(status, 200, "{live}");
    assert_eq!(stages(&live), ["Live", "Stand unvollständig"]);
    // The submitter sees the stages, never the team's work items.
    assert_eq!(section(&live, "1")["items"], json!([]));
    assert_eq!(live["may_write"], false);
    assert_eq!(
        section(&chain(&app, &org.member, &id).await.1, "1")["items"][0]["stage"],
        "Live"
    );
    Ok(())
}

async fn run_stage_job() -> laravel::Result<()> {
    RefreshStages.dispatch_sync().await
}

#[laravel::test]
async fn a_new_stage_reaches_the_submitter_without_anyone_sending_it_req_anf_03_2_dfc1(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    release(&id).await?;
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 201);
    // The first stage the job sees is recorded without feedback.
    run_stage_job().await?;
    assert_eq!(chain(&app, &org.stranger, &id).await.1["feedback"], json!([]));
    merge_request(&org.item, 5, "merged", "export").await?;
    environment(PROJECT, 1, "production", "production").await?;
    run_stage_job().await?;
    run_stage_job().await?;
    let (status, seen) = chain(&app, &org.stranger, &id).await;
    assert_eq!(status, 200, "{seen}");
    let feedback = seen["feedback"].as_array().or_abort(500)?;
    assert_eq!(feedback.len(), 1, "one change, one feedback: {seen}");
    assert_eq!(feedback[0]["section"], "2");
    assert_eq!(
        feedback[0]["text"],
        "Merkliste exportieren: Abschnitt 2 „Formate“ ist jetzt Live."
    );
    // A space whose bundle is off sends nothing more.
    set_switch("requirements", org.space.id, false).await?;
    let mut item = WorkItem::find(org.item.id).await?.or_abort(500)?;
    laravel::model::update!(item { state: "opened" }).await?;
    GitLabMergeRequest::query()
        .filter(GitLabMergeRequest::work_item_id.eq(org.item.id))
        .delete()
        .await?;
    run_stage_job().await?;
    set_switch("requirements", org.space.id, true).await?;
    assert_eq!(
        chain(&app, &org.stranger, &id).await.1["feedback"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    Ok(())
}

// Stages, limits, ownership --------------------------------------------------

async fn set_environment(name: &str, state: &str) -> laravel::Result<()> {
    let mut environment = GitLabEnvironment::query()
        .filter(GitLabEnvironment::project_id.eq(PROJECT) & GitLabEnvironment::name.eq(name))
        .first()
        .await?
        .or_abort(500)?;
    laravel::model::update!(environment { state: state }).await?;
    Ok(())
}

#[laravel::test]
async fn only_an_available_environment_counts_for_the_stage(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    release(&id).await?;
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 201);
    merge_request(&org.item, 6, "opened", "filter").await?;
    // The review app of the merge request is stopped; another environment runs.
    environment_in(PROJECT, 1, "review/filter", "development", "stopped").await?;
    environment(PROJECT, 2, "staging", "staging").await?;
    assert_eq!(stages(&chain(&app, &org.member, &id).await.1)[0], "In Umsetzung");
    set_environment("review/filter", "available").await?;
    assert_eq!(stages(&chain(&app, &org.member, &id).await.1)[0], "Auf Test");
    // Merged while production is stopped: on test, not live.
    let mut request = GitLabMergeRequest::query()
        .filter(GitLabMergeRequest::work_item_id.eq(org.item.id))
        .first()
        .await?
        .or_abort(500)?;
    laravel::model::update!(request { state: "merged" }).await?;
    environment_in(PROJECT, 3, "production", "production", "stopped").await?;
    assert_eq!(stages(&chain(&app, &org.member, &id).await.1)[0], "Auf Test");
    set_environment("production", "available").await?;
    assert_eq!(stages(&chain(&app, &org.member, &id).await.1)[0], "Live");
    Ok(())
}

#[laravel::test]
async fn a_section_links_at_most_its_limit_whatever_the_others_hold(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    let team = OrgUnit::find(org.item.org_unit_id).await?.or_abort(500)?;
    let limit = ulb_bundle_requirements::chain::MAX_ITEMS_PER_SECTION;
    let mut items = Vec::new();
    for iid in 0..=limit {
        items.push(work_item(&team, PROJECT, 100 + iid as u64, &format!("Teil {iid}")).await?);
    }
    for item in &items[..limit] {
        let (status, body) = link(&app, &org.lead, &id, "1", item.id).await;
        assert_eq!(status, 201, "{body}");
    }
    let (status, refused) = link(&app, &org.lead, &id, "1", items[limit].id).await;
    assert_eq!(status, 422, "{refused}");
    // The full section 1 leaves section 2 its own room.
    assert_eq!(link(&app, &org.lead, &id, "2", items[limit].id).await.0, 201);
    Ok(())
}

#[laravel::test]
async fn a_link_is_removed_only_through_its_own_requirement(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let first = requirement(&app, &org).await;
    let second = requirement(&app, &org).await;
    let (_, linked) = link(&app, &org.lead, &first, "1", org.item.id).await;
    let link_id = section(&linked, "1")["items"][0]["link_id"].clone();
    let foreign = json!({ "requirement_id": second, "link_id": link_id });
    assert_eq!(
        call(&app, &org.lead, "requirements.chain.unlink", &foreign).await.0,
        404
    );
    let (_, kept) = chain(&app, &org.member, &first).await;
    assert_eq!(section(&kept, "1")["items"][0]["link_id"], link_id);
    Ok(())
}

// Doors ----------------------------------------------------------------------

const COMMANDS: [&str; 3] = [
    "requirements.chain",
    "requirements.chain.link",
    "requirements.chain.unlink",
];

/// The team's list of broken chains (#289).
const GAPS: &str = "requirements.chain.gaps";

async fn door_call(app: &Application, door: usize, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    if door == 0 {
        doors::rest(app, user, command, input).await
    } else {
        doors::tool(app, user, command, input).await
    }
}

#[laravel::test]
async fn every_chain_command_answers_alike_through_rest_and_mcp(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    let mut seen = Vec::new();
    let mut gap_answers = Vec::new();
    for door in 0..2 {
        let input = json!({ "requirement_id": id, "section": "1", "work_item_id": org.item.id });
        let (status, linked) = door_call(&app, door, &org.lead, COMMANDS[1], &input).await;
        assert_eq!(status, 201, "door {door}: {linked}");
        let (status, shown) = door_call(&app, door, &org.member, COMMANDS[0], &json!({ "requirement_id": id })).await;
        assert_eq!(status, 200, "door {door}: {shown}");
        let link_id = section(&shown, "1")["items"][0]["link_id"].clone();
        let input = json!({ "requirement_id": id, "link_id": link_id });
        let (status, unlinked) = door_call(&app, door, &org.lead, COMMANDS[2], &input).await;
        assert_eq!(status, 200, "door {door}: {unlinked}");
        let refused = json!({ "requirement_id": id, "section": "1", "work_item_id": org.hidden_item.id });
        seen.push((
            door_call(&app, door, &org.lead, COMMANDS[1], &refused).await.0,
            door_call(&app, door, &org.stranger, COMMANDS[0], &json!({ "requirement_id": id }))
                .await
                .0,
            door_call(&app, door, &org.member, COMMANDS[2], &input).await.0,
        ));
        let space = json!({ "space_id": org.space.id });
        let (status, gaps) = door_call(&app, door, &org.member, GAPS, &space).await;
        assert_eq!((status, &gaps), (200, &json!([])), "door {door}");
        let (status, hidden) = door_call(&app, door, &org.stranger, GAPS, &space).await;
        gap_answers.push((status, hidden["message"].clone()));
    }
    assert_eq!(gap_answers[0], gap_answers[1], "both doors hide the space alike");
    assert_eq!(gap_answers[0].0, 404);
    assert_eq!(seen[0], seen[1], "both doors refuse alike");
    assert_eq!(seen[0], (404, 404, 403));
    let mut chain_commands: Vec<&str> = registry::commands()
        .into_iter()
        .map(|command| command.name)
        .filter(|name| name.starts_with("requirements.chain"))
        .collect();
    chain_commands.sort_unstable();
    let mut expected = [&COMMANDS[..], &[GAPS]].concat();
    expected.sort_unstable();
    assert_eq!(chain_commands, expected, "the lists name every chain command");
    Ok(())
}

#[laravel::test]
async fn the_switch_of_the_space_stops_the_chain(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = requirement(&app, &org).await;
    set_switch("requirements", org.space.id, false).await?;
    assert_eq!(chain(&app, &org.member, &id).await.0, 403);
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 403);
    assert_eq!(chain(&app, &org.stranger, &id).await.0, 404);
    Ok(())
}

// Stakeholders (#289; STK-01, STK-04) -----------------------------------------

#[laravel::test]
async fn a_stakeholder_reads_every_stage_in_plain_words_req_stk_04_1_608f(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 201);
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 201);
    let mut read = Vec::new();
    let mut look = async || {
        let (status, seen) = chain(&app, &org.stranger, &id).await;
        assert_eq!(status, 200, "{seen}");
        read.push(stages(&seen)[0].clone());
    };
    look().await;
    release(&id).await?;
    look().await;
    merge_request(&org.item, 8, "opened", "stufen").await?;
    look().await;
    environment(PROJECT, 1, "review/stufen", "development").await?;
    look().await;
    let mut request = GitLabMergeRequest::query()
        .filter(GitLabMergeRequest::work_item_id.eq(org.item.id))
        .first()
        .await?
        .or_abort(500)?;
    laravel::model::update!(request { state: "merged" }).await?;
    environment(PROJECT, 2, "production", "production").await?;
    look().await;
    assert_eq!(read, ["Eingereicht", "Freigegeben", "In Umsetzung", "Auf Test", "Live"]);
    Ok(())
}

#[laravel::test]
async fn a_section_left_out_of_the_chain_reads_incomplete_to_stakeholders_req_stk_04_2_6932(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    release(&id).await?;
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 201);
    // Nothing started yet: "Freigegeben" is true for both sections.
    assert_eq!(
        stages(&chain(&app, &org.stranger, &id).await.1),
        ["Freigegeben", "Freigegeben"]
    );
    merge_request(&org.item, 9, "opened", "teil-1").await?;
    let (_, seen) = chain(&app, &org.stranger, &id).await;
    assert_eq!(stages(&seen), ["In Umsetzung", "Stand unvollständig"]);
    assert_eq!(section(&seen, "2")["incomplete"], false, "the marker is the team's");
    // The team reads the stage and the marker, and finds the gap in its list.
    let (_, team) = chain(&app, &org.member, &id).await;
    assert_eq!(stages(&team), ["In Umsetzung", "Freigegeben"]);
    assert_eq!(section(&team, "2")["incomplete"], true);
    assert_eq!(section(&team, "1")["incomplete"], false);
    let space = json!({ "space_id": org.space.id });
    let (status, gaps) = call(&app, &org.member, GAPS, &space).await;
    assert_eq!(status, 200, "{gaps}");
    assert_eq!(gaps.as_array().map(Vec::len), Some(1), "{gaps}");
    assert_eq!(gaps[0]["section"], "2");
    assert_eq!(gaps[0]["requirement"], format!("REQ-{id}"));
    // Stakeholders never get the list, only the marker.
    assert_eq!(call(&app, &org.stranger, GAPS, &space).await.0, 404);
    // Linking the section closes the gap.
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 201);
    assert_eq!(
        stages(&chain(&app, &org.stranger, &id).await.1),
        ["In Umsetzung", "In Umsetzung"]
    );
    assert_eq!(call(&app, &org.member, GAPS, &space).await.1, json!([]));
    Ok(())
}

fn with_mail() -> Application {
    app::testing::configure()
        .with_env("MAIL_GATEWAY_FROM", "service@ulb.example")
        .with_env("MAIL_GATEWAY_SMTP_HOST", "127.0.0.1")
        .with_env("MAIL_GATEWAY_SMTP_PORT", "9")
        .with_env("MAIL_GATEWAY_SMTP_SECURITY", "none")
        .create()
}

#[laravel::test(app = with_mail)]
async fn the_submitter_gets_a_mail_with_the_new_stage_req_stk_01_1_6794(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    release(&id).await?;
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 201);
    run_stage_job().await?;
    let mails = || async {
        laravel::db::query!("SELECT * FROM outbox_entries WHERE dedupe_key LIKE 'requirement-feedback-%' ORDER BY id")
            .select_as::<app::outbox::OutboxEntry>()
            .await
    };
    assert!(mails().await?.is_empty(), "the first stage is no change");
    let mut item = WorkItem::find(org.item.id).await?.or_abort(500)?;
    laravel::model::update!(item { state: "closed" }).await?;
    run_stage_job().await?;
    run_stage_job().await?;
    let sent = mails().await?;
    assert_eq!(sent.len(), 1, "one change, one mail");
    let mail: Value = serde_json::from_str(&sent[0].payload).expect("payload is JSON");
    assert_eq!(mail["to"], json!([org.stranger.email]));
    assert_eq!(mail["subject"], format!("REQ-{id}: Live"));
    assert_eq!(
        mail["text"],
        "Merkliste exportieren: Abschnitt 2 „Formate“ ist jetzt Live."
    );
    // The team member who wrote nothing and submitted nothing gets none.
    assert!(!sent[0].payload.contains(&org.member.email));
    Ok(())
}

#[laravel::test]
async fn a_stakeholder_sees_where_each_section_can_be_looked_at_req_stk_01_2_e87c(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    release(&id).await?;
    assert_eq!(link(&app, &org.lead, &id, "1", org.item.id).await.0, 201);
    merge_request(&org.item, 6, "opened", "filter").await?;
    // In progress: nothing to look at yet, though environments exist.
    environment_in(PROJECT, 1, "review/filter", "development", "stopped").await?;
    // "qa" comes first by name: the review app must win on its own merit.
    environment(PROJECT, 2, "qa", "staging").await?;
    let (status, seen) = chain(&app, &org.stranger, &id).await;
    assert_eq!(status, 200, "{seen}");
    assert_eq!(section(&seen, "1")["environment"], Value::Null, "{seen}");
    // On test: the review app of the open merge request, with its link;
    // a merged one's review app, though running and first by name, is old.
    set_environment("review/filter", "available").await?;
    merge_request(&org.item, 5, "merged", "alt").await?;
    environment(PROJECT, 4, "review/alt", "development").await?;
    let (_, seen) = chain(&app, &org.stranger, &id).await;
    assert_eq!(stages(&seen)[0], "Auf Test");
    assert_eq!(
        section(&seen, "1")["environment"],
        json!({ "name": "review/filter", "url": "https://1.example.test" })
    );
    assert_eq!(
        section(&seen, "2")["environment"],
        Value::Null,
        "a section without work items"
    );
    // Live: production.
    environment(PROJECT, 3, "production", "production").await?;
    let (_, seen) = chain(&app, &org.stranger, &id).await;
    assert_eq!(stages(&seen)[0], "Live");
    assert_eq!(
        section(&seen, "1")["environment"],
        json!({ "name": "production", "url": "https://3.example.test" })
    );
    // The team reads the same place.
    let (_, team) = chain(&app, &org.member, &id).await;
    assert_eq!(section(&team, "1")["environment"], section(&seen, "1")["environment"]);
    Ok(())
}

#[laravel::test(app = with_mail)]
async fn a_submitter_who_can_no_longer_read_the_requirement_gets_no_mail(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = submitted(&app, &org).await;
    release(&id).await?;
    assert_eq!(link(&app, &org.lead, &id, "2", org.item.id).await.0, 201);
    run_stage_job().await?;
    // Hidden from the submitter (here by a flag; a class above their
    // clearance hides it the same way, CLS-02.9).
    let flag = json!({ "reference": format!("REQ-{id}") });
    let (status, body) = call(&app, &org.lead, "v4.flags.store", &flag).await;
    assert_eq!(status, 201, "{body}");
    let mut item = WorkItem::find(org.item.id).await?.or_abort(500)?;
    laravel::model::update!(item { state: "closed" }).await?;
    run_stage_job().await?;
    run_stage_job().await?;
    let sent: Vec<app::outbox::OutboxEntry> =
        laravel::db::query!("SELECT * FROM outbox_entries WHERE dedupe_key LIKE 'requirement-feedback-%' ORDER BY id")
            .select_as()
            .await?;
    assert!(sent.is_empty(), "no mail about what the submitter cannot read");
    Ok(())
}
