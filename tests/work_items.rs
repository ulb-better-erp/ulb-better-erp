//! Bundle gitlab-sync, slice #19 (GRD-07, GRD-08, GRD-09, ANF-09): work
//! items stored in GitLab and synced both ways, on REST and MCP alike.
//! GitLab is the fake of `tests/fake_gitlab`, one per test, serving the
//! recorded answers of `crates/bundles/gitlab-sync/recorded/` plus answers
//! the test adds once it knows a work item's number.

use app::bundles::gitlab_sync::models::{GitLabGroupLink, GitLabPullCursor, WorkItem};
use app::bundles::gitlab_sync::sync::{CREATE_KIND, PullGitLabIssues};
use app::events::log::ArtifactEvent;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::{self, OutboxEntry, Report};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::reference::RefId;

mod admission;
mod doors;
mod fake_gitlab;

/// A fake GitLab of the test's own with the recorded structure.
fn with_gitlab() -> Application {
    fake_gitlab::fresh(&["healthy"])
}

/// A fake GitLab of the test's own with the structure and the recorded
/// issues of three pulls.
fn with_recorded_issues() -> Application {
    fake_gitlab::fresh(&["healthy", "work_items"])
}

const ISSUES: &str = "/api/v4/projects/101/issues";
const PULL: &str = "GET /api/v4/groups/10/issues?scope=all&state=all&order_by=updated_at&sort=asc&per_page=100&page=1";

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// Calls `name` on both doors and asserts they answer alike; the answer.
/// Only for commands that change nothing.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 < 300 {
        assert_eq!(rest.1, mcp.1, "{name}");
    }
    rest
}

/// The department IT linked to the root group `ulb/it`, its teams Web
/// (group 11, projects 101 and 102) and Data (group 12, project 103).
struct Org {
    department: OrgUnit,
    web: OrgUnit,
    data: OrgUnit,
}

async fn unit(parent: &OrgUnit, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: Some(parent.id),
        kind_id: parent.kind_id,
        name: name
    })
    .await
    .expect("unit")
}

async fn link(unit: &OrgUnit, group: u64, path: &str, level: &str) {
    create!(GitLabGroupLink {
        org_unit_id: unit.id,
        group_id: group,
        group_path: path,
        level: level
    })
    .await
    .expect("link");
}

async fn org() -> Org {
    let root = admission::root().await;
    let department = unit(&root, "IT").await;
    let web = unit(&department, "Web").await;
    let data = unit(&department, "Daten").await;
    link(&department, 10, "ulb/it", "department").await;
    link(&web, 11, "ulb/it/web", "team").await;
    link(&data, 12, "ulb/it/data", "team").await;
    Org { department, web, data }
}

/// A member of the root with a root role holding the operator's key.
async fn operator() -> User {
    let user = admission::member().await;
    let root = admission::root().await;
    app::roles::give_root_role(
        "GitLab-Betrieb",
        |entry| entry.key == "gitlab_sync.manage",
        user.id,
        root.id,
    )
    .await
    .expect("role");
    user
}

/// A member of an isolated institute beside the department: it does not
/// see the department's units.
async fn outsider() -> User {
    let root = admission::root().await;
    let kind = create!(OrgUnitKind {
        key: "institute",
        label: "Institut",
        isolated: true,
        owns_services: false
    })
    .await
    .expect("kind");
    let institute = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind.id,
        name: "Institut"
    })
    .await
    .expect("institute");
    let user = User::factory().create().await.expect("account");
    create!(OrgUnitMember {
        org_unit_id: institute.id,
        user_id: user.id
    })
    .await
    .expect("member");
    app::roles::give_root_role("Institut-Leitung", |entry| !entry.root_only, user.id, institute.id)
        .await
        .expect("role");
    user
}

/// GitLab's issue `iid` in project 101 for work item `number`.
fn issue(number: u64, iid: u64, title: &str, state: &str, updated: &str) -> Value {
    json!({
        "id": 50_000 + number, "iid": iid, "project_id": 101, "title": title, "state": state,
        "description": format!("<!-- ulb:WI-{number} -->"),
        "web_url": format!("https://git.example.test/ulb/it/web/portal/-/issues/{iid}"),
        "created_at": "2026-11-20T08:00:00.000Z", "updated_at": updated,
        "author": { "id": 40, "username": "ulb-platform", "name": "Platform Bot" },
    })
}

fn search(number: u64) -> String {
    format!("GET {ISSUES}?search=ulb%3AWI-{number}&in=description&per_page=100&page=1")
}

fn number(view: &Value) -> u64 {
    view["number"].as_u64().unwrap_or_else(|| panic!("no number in {view}"))
}

async fn stored(number: u64) -> WorkItem {
    WorkItem::find(number).await.expect("query").expect("work item")
}

async fn events_of(number: u64) -> Vec<ArtifactEvent> {
    ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq("WI") & ArtifactEvent::artifact_number.eq(number))
        .order_by(ArtifactEvent::id)
        .get()
        .await
        .expect("events")
}

fn values(event: &ArtifactEvent) -> (Option<Value>, Option<Value>) {
    (
        event.before.as_ref().map(|json| json.0.clone()),
        event.after.as_ref().map(|json| json.0.clone()),
    )
}

async fn deliver() -> Report {
    outbox::deliver_due(10).await.expect("delivery")
}

fn store_input(unit: &OrgUnit, project: u64, title: &str) -> Value {
    json!({ "org_unit_id": unit.id, "project_id": project, "title": title })
}

// req: GRD-01.1
#[laravel::test(app = with_gitlab)]
async fn a_work_item_created_in_the_platform_becomes_a_gitlab_issue(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let writer = admission::lead().await;

    let (status, created) = doors::rest(
        &app,
        &writer,
        command("gitlab_sync.items.store"),
        &store_input(&org.web, 101, "  Katalogexport  "),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let wi = number(&created);
    assert_eq!(
        created,
        json!({
            "id": format!("WI-{wi}"), "number": wi, "org_unit_id": org.web.id, "title": "Katalogexport",
            "state": "opened", "sync_state": "pending", "project_id": 101, "iid": null, "web_url": null,
        })
    );
    let (status, view) = both(&app, &writer, "gitlab_sync.items.show", &json!({ "item_id": wi })).await;
    assert_eq!((status, &view), (200, &created));
    let (status, body) = doors::tool(
        &app,
        &writer,
        command("gitlab_sync.items.update"),
        &json!({ "item_id": wi, "state": "closed" }),
    )
    .await;
    assert_eq!(
        (status, body["message"].as_str()),
        (409, Some("the work item is not in GitLab yet: change it once it is"))
    );

    gitlab.answer(&search(wi), 200, json!([]));
    gitlab.answer(
        &format!("POST {ISSUES}"),
        201,
        issue(wi, 7, "Katalogexport", "opened", "2026-11-20T08:00:00.000Z"),
    );
    assert_eq!(deliver().await.done, 1);
    let posted: Vec<Value> = gitlab
        .seen()
        .into_iter()
        .filter(|seen| seen.key == format!("POST {ISSUES}"))
        .map(|seen| seen.body)
        .collect();
    assert_eq!(
        posted,
        vec![json!({ "title": "Katalogexport", "description": format!("<!-- ulb:WI-{wi} -->") })]
    );
    let (_, view) = both(&app, &writer, "gitlab_sync.items.show", &json!({ "item_id": wi })).await;
    assert_eq!(view["sync_state"], "synced");
    assert_eq!(view["iid"], 7);
    assert_eq!(view["web_url"], "https://git.example.test/ulb/it/web/portal/-/issues/7");

    let events = events_of(wi).await;
    assert_eq!(events.len(), 1, "taking GitLab's ids changes neither title nor state");
    assert_eq!(
        (events[0].action.as_str(), events[0].source.as_str(), events[0].actor_id),
        ("created", "platform", Some(writer.id))
    );
    assert_eq!(
        values(&events[0]),
        (None, Some(json!({ "title": "Katalogexport", "state": "opened" })))
    );

    let (status, list) = both(
        &app,
        &writer,
        "gitlab_sync.items.index",
        &json!({ "org_unit_id": org.web.id }),
    )
    .await;
    assert_eq!((status, list["items"].as_array().map(Vec::len)), (200, Some(1)));
    let (_, list) = both(
        &app,
        &writer,
        "gitlab_sync.items.index",
        &json!({ "org_unit_id": org.web.id, "before": wi }),
    )
    .await;
    assert_eq!(list, json!({ "items": [] }));
}

// req: GRD-15.1, WI-10.1
#[laravel::test(app = with_gitlab)]
async fn a_change_in_the_platform_goes_to_gitlab_and_into_the_history(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let writer = admission::lead().await;
    let (_, created) = doors::tool(
        &app,
        &writer,
        command("gitlab_sync.items.store"),
        &store_input(&org.web, 101, "Suche"),
    )
    .await;
    let wi = number(&created);
    gitlab.answer(
        &search(wi),
        200,
        json!([issue(wi, 3, "Suche", "opened", "2026-11-20T08:00:00.000Z")]),
    );
    assert_eq!(
        deliver().await.done,
        1,
        "an issue with the marker is taken, not created again"
    );
    assert!(gitlab.seen().iter().all(|seen| !seen.key.starts_with("POST")));

    let update = command("gitlab_sync.items.update");
    let (status, accepted) = doors::rest(
        &app,
        &writer,
        update,
        &json!({ "item_id": wi, "title": "Suche neu", "state": "closed" }),
    )
    .await;
    assert_eq!((status, accepted["sync_state"].as_str()), (202, Some("pending")));
    assert_eq!(accepted["title"], "Suche", "GitLab's answer decides");
    gitlab.answer(
        &format!("PUT {ISSUES}/3"),
        200,
        json!(issue(wi, 3, "Suche neu", "closed", "2026-11-20T09:00:00.000Z")),
    );
    assert_eq!(deliver().await.done, 1);
    let sent: Vec<Value> = gitlab
        .seen()
        .into_iter()
        .filter(|seen| seen.key.starts_with("PUT"))
        .map(|seen| seen.body)
        .collect();
    assert_eq!(sent, vec![json!({ "title": "Suche neu", "state_event": "close" })]);
    let item = stored(wi).await;
    assert_eq!(
        (item.title.as_str(), item.state.as_str(), item.sync_state.as_str()),
        ("Suche neu", "closed", "synced")
    );
    let events = events_of(wi).await;
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[1].action.as_str(), events[1].source.as_str(), events[1].actor_id),
        ("updated", "platform", Some(writer.id))
    );
    assert_eq!(
        values(&events[1]),
        (
            Some(json!({ "title": "Suche", "state": "opened" })),
            Some(json!({ "title": "Suche neu", "state": "closed" }))
        )
    );
    assert_eq!(events[1].fields.0, vec!["state".to_owned(), "title".to_owned()]);
}

#[laravel::test(app = with_gitlab)]
async fn a_change_gitlab_refuses_marks_the_work_item_failed(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let writer = admission::lead().await;
    let (_, created) = doors::rest(
        &app,
        &writer,
        command("gitlab_sync.items.store"),
        &store_input(&org.web, 101, "Export"),
    )
    .await;
    let wi = number(&created);
    gitlab.answer(
        &search(wi),
        200,
        json!([issue(wi, 9, "Export", "opened", "2026-11-20T08:00:00.000Z")]),
    );
    deliver().await;
    let input = json!({ "item_id": wi, "state": "closed" });
    assert_eq!(
        doors::rest(&app, &writer, command("gitlab_sync.items.update"), &input)
            .await
            .0,
        202
    );
    gitlab.answer(&format!("PUT {ISSUES}/9"), 404, json!({ "message": "404 Not found" }));
    assert_eq!(deliver().await.failed, 1);
    assert_eq!(stored(wi).await.sync_state, "failed");
    assert_eq!(events_of(wi).await.len(), 1, "nothing changed");
    gitlab.answer(&format!("PUT {ISSUES}/9"), 503, json!({ "message": "busy" }));
    assert_eq!(
        doors::rest(&app, &writer, command("gitlab_sync.items.update"), &input)
            .await
            .0,
        202
    );
    assert_eq!(deliver().await.retrying, 1, "GitLab busy: try again");
}

#[laravel::test]
async fn without_gitlab_the_outbox_waits(_app: Application) {
    let org = org().await;
    let item = create!(WorkItem {
        org_unit_id: org.web.id,
        gitlab_project_id: 101_u64,
        title: "Export",
        state: "opened",
        sync_state: "pending"
    })
    .await
    .expect("item");
    outbox::record(
        CREATE_KIND,
        &format!("{CREATE_KIND}:WI-{}", item.id),
        &json!({ "item": item.id }),
    )
    .await
    .expect("recorded");
    assert_eq!(deliver().await.retrying, 1);
    let entry = OutboxEntry::query().first().await.expect("query").expect("entry");
    assert_eq!(entry.last_error.as_deref(), Some("GitLab is not configured"));
    outbox::record(CREATE_KIND, "gitlab.issue.create:broken", &json!({ "item": "x" }))
        .await
        .expect("recorded");
    outbox::record(
        CREATE_KIND,
        "gitlab.issue.create:gone",
        &json!({ "item": item.id + 1000 }),
    )
    .await
    .expect("recorded");
    outbox::record(
        "gitlab.issue.update",
        "gitlab.issue.update:broken",
        &json!({ "item": item.id }),
    )
    .await
    .expect("recorded");
    assert_eq!(deliver().await.failed, 3, "payloads that no retry fixes");
}

#[laravel::test(app = with_gitlab)]
async fn only_writers_of_the_unit_create_and_change_and_only_who_sees_it_reads(app: Application) {
    let org = org().await;
    let writer = admission::lead().await;
    let reader = admission::member().await;
    let outsider = outsider().await;
    let (_, created) = doors::rest(
        &app,
        &writer,
        command("gitlab_sync.items.store"),
        &store_input(&org.web, 101, "Export"),
    )
    .await;
    let wi = number(&created);

    let store = "gitlab_sync.items.store";
    assert_eq!(
        both(&app, &reader, store, &store_input(&org.web, 101, "x")).await.0,
        403
    );
    assert_eq!(
        both(&app, &outsider, store, &store_input(&org.web, 101, "x")).await.0,
        404
    );
    let update = "gitlab_sync.items.update";
    assert_eq!(
        both(&app, &reader, update, &json!({ "item_id": wi, "title": "x" }))
            .await
            .0,
        403
    );
    assert_eq!(
        both(&app, &outsider, update, &json!({ "item_id": wi, "title": "x" }))
            .await
            .0,
        404
    );
    assert_eq!(
        both(&app, &reader, "gitlab_sync.items.show", &json!({ "item_id": wi }))
            .await
            .0,
        200
    );
    assert_eq!(
        both(&app, &outsider, "gitlab_sync.items.show", &json!({ "item_id": wi }))
            .await
            .0,
        404
    );
    assert_eq!(
        both(
            &app,
            &outsider,
            "gitlab_sync.items.show",
            &json!({ "item_id": wi + 1000 })
        )
        .await
        .0,
        404
    );
    assert_eq!(
        both(
            &app,
            &outsider,
            "gitlab_sync.items.index",
            &json!({ "org_unit_id": org.web.id })
        )
        .await
        .0,
        404
    );
    assert_eq!(
        both(
            &app,
            &reader,
            "gitlab_sync.items.index",
            &json!({ "org_unit_id": org.web.id + 1000 })
        )
        .await
        .0,
        404
    );
    assert_eq!(WorkItem::query().get().await.expect("items").len(), 1);

    let id = RefId::new("WI", wi).expect("id");
    let badges = app::references::resolve(reader.id, std::slice::from_ref(&id))
        .await
        .expect("badges");
    let shown: Vec<(&str, &str, &str, &str)> = badges
        .iter()
        .map(|badge| (badge.id.as_str(), badge.kind, badge.title.as_str(), badge.class))
        .collect();
    let name = format!("WI-{wi}");
    assert_eq!(shown, vec![(name.as_str(), "Arbeitspaket", "Export", "V2")]);
    assert_eq!(badges[0].summary, format!("Arbeitspaket von ORG-{}, offen", org.web.id));
    let hidden = app::references::resolve(outsider.id, &[id]).await.expect("badges");
    assert_eq!(hidden.len(), 0, "an invisible work item resolves like a missing one");
}

// req: GRD-09.1
#[laravel::test(app = with_gitlab)]
async fn a_work_item_lives_in_a_project_of_its_team(app: Application) {
    let org = org().await;
    let writer = admission::lead().await;
    let store = command("gitlab_sync.items.store");
    let refused = [
        (
            store_input(&org.department, 101, "x"),
            "the unit is not linked to a GitLab team group",
        ),
        (
            store_input(&org.web, 103, "x"),
            "the project is not one of the unit's team in GitLab",
        ),
        (
            store_input(&org.web, 104, "x"),
            "the project is not one of the unit's team in GitLab",
        ),
        (store_input(&org.web, 101, "   "), "the title needs 1 to 255 characters"),
        (
            store_input(&org.web, 101, "a\u{7}b"),
            "the title must not hold control characters",
        ),
    ];
    for (input, message) in refused {
        let (status, body) = doors::rest(&app, &writer, store, &input).await;
        assert_eq!((status, body["message"].as_str()), (422, Some(message)), "{input}");
    }
    let (_, created) = doors::rest(&app, &writer, store, &store_input(&org.data, 103, "Index")).await;
    let update = command("gitlab_sync.items.update");
    let (status, body) = doors::rest(&app, &writer, update, &json!({ "item_id": number(&created) })).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("give a title or a state"))
    );
    assert_eq!(OutboxEntry::query().get().await.expect("entries").len(), 1);
}

// req: GRD-07.1, GRD-08.1
#[laravel::test(app = with_recorded_issues)]
async fn work_in_gitlab_shows_up_in_the_platform(app: Application) {
    let org = org().await;
    let operator = operator().await;
    let sync = command("gitlab_sync.sync");

    let (status, report) = doors::rest(&app, &operator, sync, &json!({})).await;
    assert_eq!(status, 200, "{report}");
    assert_eq!(report, json!({ "read": 3, "created": 2, "changed": 0, "skipped": 1 }));
    let items = WorkItem::query().order_by(WorkItem::id).get().await.expect("items");
    let owners: Vec<(u64, Option<u64>, &str)> = items
        .iter()
        .map(|item| (item.org_unit_id, item.gitlab_issue_id, item.sync_state.as_str()))
        .collect();
    assert_eq!(
        owners,
        vec![(org.web.id, Some(9001), "synced"), (org.data.id, Some(9101), "synced")],
        "the handbook belongs to no team"
    );
    let from_gitlab = &items[1];
    let events = events_of(from_gitlab.id).await;
    assert_eq!(events.len(), 1);
    assert_eq!(
        (
            events[0].action.as_str(),
            events[0].source.as_str(),
            events[0].actor_name.as_deref()
        ),
        ("created", "gitlab", Some("Grace Hopper"))
    );
    assert_eq!(events[0].external_id.as_deref(), Some("issue/9101/created"));
    assert_eq!(
        events[0].occurred_at.as_millisecond(),
        1_795_255_200_000,
        "GitLab's time"
    );

    let (_, report) = doors::tool(&app, &operator, sync, &json!({})).await;
    assert_eq!(report, json!({ "read": 2, "created": 0, "changed": 1, "skipped": 1 }));
    let item = stored(from_gitlab.id).await;
    assert_eq!(
        (item.title.as_str(), item.state.as_str()),
        ("Suchindex neu aufbauen (Solr)", "closed")
    );
    let events = events_of(item.id).await;
    assert_eq!(events.len(), 2);
    assert_eq!(
        (
            events[1].action.as_str(),
            events[1].source.as_str(),
            events[1].actor_id,
            events[1].actor_name.as_deref()
        ),
        ("updated", "gitlab", None, None)
    );
    assert_eq!(
        events[1].occurred_at.as_millisecond(),
        1_795_329_000_000,
        "07:30 at +01:00"
    );
    assert_eq!(
        events[1].external_id.as_deref(),
        Some("issue/9101/2026-11-22T07:30:00.000+01:00")
    );

    let (_, report) = doors::rest(&app, &operator, sync, &json!({})).await;
    assert_eq!(report, json!({ "read": 1, "created": 0, "changed": 0, "skipped": 0 }));
    let cursor = GitLabPullCursor::query().first().await.expect("query").expect("cursor");
    assert_eq!(
        (cursor.group_id, cursor.updated_after.as_str()),
        (10, "2026-11-22T07:30:00.000+01:00")
    );
    assert_eq!(events_of(item.id).await.len(), 2, "a repeated pull records nothing");
    let (status, view) = both(
        &app,
        &operator,
        "gitlab_sync.items.show",
        &json!({ "item_id": item.id }),
    )
    .await;
    assert_eq!(
        (status, view["web_url"].as_str()),
        (200, Some("https://git.example.test/ulb/it/data/catalog/-/issues/4"))
    );
}

#[laravel::test(app = with_gitlab)]
async fn the_pull_finds_the_platforms_own_issue_by_its_marker(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let writer = admission::lead().await;
    let operator = operator().await;
    let (_, created) = doors::rest(
        &app,
        &writer,
        command("gitlab_sync.items.store"),
        &store_input(&org.web, 101, "Export"),
    )
    .await;
    let wi = number(&created);
    gitlab.answer(
        PULL,
        200,
        json!([issue(wi, 5, "Export", "opened", "2026-11-20T08:00:00.000Z")]),
    );
    let (_, report) = doors::rest(&app, &operator, command("gitlab_sync.sync"), &json!({})).await;
    assert_eq!(report, json!({ "read": 1, "created": 0, "changed": 0, "skipped": 0 }));
    let item = stored(wi).await;
    assert_eq!((item.gitlab_iid, item.sync_state.as_str()), (Some(5), "synced"));
    assert_eq!(WorkItem::query().get().await.expect("items").len(), 1);
    assert_eq!(deliver().await.done, 1, "the outbox finds the issue taken");
    assert!(gitlab.seen().iter().all(|seen| !seen.key.starts_with("POST")));
}

#[laravel::test]
async fn the_pull_needs_the_operator_and_a_gitlab(app: Application) {
    let operator = operator().await;
    let lead = admission::lead().await;
    let sync = command("gitlab_sync.sync");
    assert_eq!(doors::rest(&app, &lead, sync, &json!({})).await.0, 403);
    let (status, body) = doors::tool(&app, &operator, sync, &json!({})).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("GitLab is not configured"))
    );
    app.job(PullGitLabIssues).await.assert_succeeded();
    assert_eq!(GitLabPullCursor::query().get().await.expect("cursors").len(), 0);
}

#[laravel::test(app = with_recorded_issues)]
async fn the_scheduled_pull_runs_while_the_bundle_is_on(app: Application) {
    org().await;
    app::registry::set_switch("gitlab-sync", 0, false)
        .await
        .expect("switch");
    app.job(PullGitLabIssues).await.assert_succeeded();
    assert_eq!(WorkItem::query().get().await.expect("items").len(), 0, "switched off");
    app::registry::set_switch("gitlab-sync", 0, true).await.expect("switch");
    app.job(PullGitLabIssues).await.assert_succeeded();
    assert_eq!(WorkItem::query().get().await.expect("items").len(), 2);
}

#[laravel::test(app = with_gitlab)]
async fn a_work_item_made_from_an_artifact_links_to_it_both_ways(app: Application) {
    let org = org().await;
    let writer = admission::lead().await;
    let (_, source) = doors::rest(
        &app,
        &writer,
        command("gitlab_sync.items.store"),
        &store_input(&org.web, 101, "Anfrage"),
    )
    .await;
    let source = format!("WI-{}", number(&source));
    // Unknown, malformed and invisible artifacts look alike; nothing is stored.
    let outsider = outsider().await;
    let before = WorkItem::query().count().await.expect("count");
    for (user, from) in [
        (&writer, "TK-999999"),
        (&writer, "kaputt"),
        (&outsider, source.as_str()),
    ] {
        let mut input = store_input(&org.web, 101, "Aus Anfrage");
        input["from"] = json!(from);
        let (status, body) = both(&app, user, "gitlab_sync.items.store", &input).await;
        assert!(matches!(status, 403 | 404 | 422), "{from}: {status} {body}");
        if user.id == writer.id {
            assert_eq!(
                (status, body["message"].as_str()),
                (422, Some("from: no visible artifact with this ID"))
            );
        }
    }
    assert_eq!(WorkItem::query().count().await.expect("count"), before);
    let mut input = store_input(&org.web, 101, "Aus Anfrage");
    input["from"] = json!(format!(" {source} "));
    let (status, made) = doors::tool(&app, &writer, command("gitlab_sync.items.store"), &input).await;
    assert_eq!(status, 201, "{made}");
    let made = format!("WI-{}", number(&made));
    let (_, links) = app::references::links_of(writer.id, &source)
        .await
        .expect("links")
        .expect("visible");
    let others: Vec<&str> = links.iter().map(|link| link.other.id.as_str()).collect();
    assert_eq!(others, [made.as_str()]);
    let (_, links) = app::references::links_of(writer.id, &made)
        .await
        .expect("links")
        .expect("visible");
    assert_eq!(
        links.iter().map(|link| link.other.id.clone()).collect::<Vec<_>>(),
        [source]
    );
}
