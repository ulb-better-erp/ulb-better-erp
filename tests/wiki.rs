//! Bundle `wiki`, slice #35 (CHT-08, GRD-04): the wiki of a team space,
//! stored in the GitLab group wiki of the space's team, synced both ways,
//! on REST and MCP alike. GitLab is the fake of `tests/fake_gitlab`, one per
//! test, with the group wiki's answers the test adds. The rules and the
//! requests are tested in `crates/bundles/wiki/src/tests.rs`.

use app::bundles::gitlab_sync::models::GitLabGroupLink;
use app::bundles::wiki::WikiPage;
use app::bundles::wiki::sync::{CREATE_KIND, PullWikis, UPDATE_KIND};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::{self, OutboxEntry, Report};
use app::registry::{Command, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod doors;
mod fake_gitlab;

/// A fake GitLab of the test's own.
fn with_gitlab() -> Application {
    fake_gitlab::fresh(&["healthy"])
}

/// The team Web's group in the fake: `ulb/it/web`, id 11.
const GROUP: u64 = 11;
const LIST: &str = "GET /api/v4/groups/11/wikis?with_content=1";
const CREATE: &str = "POST /api/v4/groups/11/wikis";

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

/// The team Web with its space and its link to GitLab group 11, a lead
/// (role "Leitung", holds `wiki.edit`), a plain member, a member of the
/// department above (sees the space, cannot edit) and a member of an
/// isolated institute (sees nothing). The team Daten has a space but no
/// GitLab link.
struct Org {
    space: Space,
    unlinked: Space,
    lead: User,
    member: User,
    above: User,
    /// The department's lead: holds `wiki.edit` on both teams.
    head: User,
    stranger: User,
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
        parent_id: parent.map(|parent| parent.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .expect("unit")
}

async fn join(unit: &OrgUnit, lead: bool) -> User {
    let user = User::factory().create().await.expect("account");
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .expect("member");
    if lead {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, unit.id)
            .await
            .expect("role");
    }
    user
}

async fn space(team: &OrgUnit, name: &str) -> Space {
    create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await
    .expect("space")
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
    let root = unit(None, &kind("directorate", false, false).await, "Organisation").await;
    let team_kind = kind("team", false, true).await;
    let department = unit(Some(&root), &kind("department", false, false).await, "IT").await;
    let web = unit(Some(&department), &team_kind, "Web").await;
    let data = unit(Some(&department), &team_kind, "Daten").await;
    let institute = unit(Some(&root), &kind("institute", true, false).await, "Institut").await;
    let institute_team = unit(Some(&institute), &team_kind, "Institutsteam").await;
    link(&department, 10, "ulb/it", "department").await;
    link(&web, GROUP, "ulb/it/web", "team").await;
    Org {
        space: space(&web, "Web").await,
        unlinked: space(&data, "Daten").await,
        lead: join(&web, true).await,
        member: join(&web, false).await,
        above: join(&department, false).await,
        head: join(&department, true).await,
        stranger: join(&institute_team, false).await,
    }
}

fn page(slug: &str, title: &str, content: &str) -> Value {
    json!({ "slug": slug, "title": title, "content": content, "format": "markdown", "encoding": "UTF-8" })
}

fn id(view: &Value) -> u64 {
    view["id"].as_u64().unwrap_or_else(|| panic!("no id in {view}"))
}

async fn stored(id: u64) -> WikiPage {
    WikiPage::find(id).await.expect("query").expect("page")
}

async fn deliver() -> Report {
    outbox::deliver_due(10).await.expect("delivery")
}

async fn entries(kind: &str) -> Vec<OutboxEntry> {
    OutboxEntry::query()
        .filter(OutboxEntry::kind.eq(kind))
        .order_by(OutboxEntry::id)
        .get()
        .await
        .expect("entries")
}

fn new_page(space: &Space, title: &str, content: &str) -> Value {
    json!({ "space_id": space.id, "title": title, "content": content })
}

// Criterion 1: each team space has a wiki backed by the team's GitLab wiki.

#[laravel::test(app = with_gitlab)]
async fn a_page_written_in_the_platform_is_stored_in_the_team_s_gitlab_wiki_req_grd_01_2_10fb(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let (status, created) = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "  Erste Schritte ", "Willkommen"),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["title"], "Erste Schritte");
    assert_eq!(created["sync_state"], "pending");
    assert_eq!(created["slug"], Value::Null);
    assert_eq!(created["version"], 1);
    assert_eq!(created["web_url"], Value::Null, "not in GitLab yet");
    assert_eq!(entries(CREATE_KIND).await.len(), 1);

    gitlab.answer(
        "GET /api/v4/groups/11/wikis/Erste-Schritte",
        404,
        json!({ "message": "404 Not found" }),
    );
    gitlab.answer(CREATE, 201, page("Erste-Schritte", "Erste Schritte", "Willkommen"));
    assert_eq!(deliver().await.done, 1);
    let sent: Vec<_> = gitlab.seen().into_iter().filter(|seen| seen.key == CREATE).collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].body,
        json!({ "title": "Erste Schritte", "content": "Willkommen", "format": "markdown" })
    );
    assert_eq!(sent[0].token.as_deref(), Some(gitlab.token.as_str()));

    let row = stored(id(&created)).await;
    assert_eq!(row.slug.as_deref(), Some("Erste-Schritte"));
    assert_eq!(row.sync_state, "synced");
    assert_eq!(row.group_id, GROUP);
    let (status, shown) = both(
        &app,
        &org.member,
        "wiki.show",
        &json!({ "space_id": org.space.id, "page_id": row.id }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["content"], "Willkommen");
    assert_eq!(
        shown["web_url"],
        format!("{}/groups/ulb/it/web/-/wikis/Erste-Schritte", gitlab.url)
    );
    let (status, wiki) = both(&app, &org.member, "wiki.index", &json!({ "space_id": org.space.id })).await;
    assert_eq!(status, 200, "{wiki}");
    assert_eq!(wiki["gitlab"]["group_path"], "ulb/it/web");
    assert_eq!(
        wiki["gitlab"]["web_url"],
        format!("{}/groups/ulb/it/web/-/wikis", gitlab.url)
    );
    assert_eq!(wiki["can_edit"], false, "a plain member reads");
    assert_eq!(wiki["pages"].as_array().map(Vec::len), Some(1));
}

#[laravel::test(app = with_gitlab)]
async fn a_repeated_delivery_finds_its_page_and_a_page_of_gitlab_is_never_overwritten(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let first = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Ablauf", "A"),
    )
    .await
    .1;
    // An earlier delivery made the page; its answer was lost.
    gitlab.answer("GET /api/v4/groups/11/wikis/Ablauf", 200, page("Ablauf", "Ablauf", "A"));
    assert_eq!(deliver().await.done, 1);
    assert!(gitlab.seen().iter().all(|seen| seen.key != CREATE), "no second page");
    assert_eq!(stored(id(&first)).await.sync_state, "synced");

    // GitLab has a page of that title with another text (written there in between).
    let second = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Regeln", "mein Text"),
    )
    .await
    .1;
    gitlab.answer(
        "GET /api/v4/groups/11/wikis/Regeln",
        200,
        page("Regeln", "Regeln", "GitLabs Text"),
    );
    let report = deliver().await;
    assert_eq!(report.failed, 1, "{report:?}");
    assert!(
        gitlab.seen().iter().all(|seen| !seen.key.starts_with("PUT")),
        "nothing overwritten"
    );
    assert_eq!(stored(id(&second)).await.sync_state, "failed");
}

#[laravel::test(app = with_gitlab)]
async fn gitlab_away_is_retried_and_a_refusal_shows_as_failed(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let created = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Neu", "x"),
    )
    .await
    .1;
    gitlab.answer("GET /api/v4/groups/11/wikis/Neu", 503, json!({}));
    let report = deliver().await;
    assert_eq!((report.done, report.retrying, report.failed), (0, 1, 0), "{report:?}");
    assert_eq!(stored(id(&created)).await.sync_state, "pending");

    let (other, _) = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Kaputt", "x"),
    )
    .await;
    assert_eq!(other, 201);
    gitlab.answer("GET /api/v4/groups/11/wikis/Kaputt", 404, json!({}));
    gitlab.answer(CREATE, 400, json!({ "message": "invalid" }));
    let row = WikiPage::first_where(WikiPage::title.eq("Kaputt"))
        .await
        .expect("query")
        .expect("row");
    // The retried entry of "Neu" is not due yet; "Kaputt" is refused for good.
    assert_eq!(deliver().await.failed, 1);
    assert_eq!(stored(row.id).await.sync_state, "failed");

    // A failed page is written again: the change creates it anew.
    let (status, changed) = doors::rest(
        &app,
        &org.lead,
        command("wiki.update"),
        &json!({ "space_id": org.space.id, "page_id": row.id, "content": "y", "version": 1 }),
    )
    .await;
    assert_eq!(status, 202, "{changed}");
    assert_eq!(changed["sync_state"], "pending");
    assert_eq!(entries(CREATE_KIND).await.len(), 3);
}

// Criterion 2: pages are edited in the platform; changes made in GitLab
// appear in the platform.

async fn synced_page(app: &Application, org: &Org, title: &str, slug: &str, content: &str) -> u64 {
    let gitlab = fake_gitlab::current();
    let created = doors::rest(
        app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, title, content),
    )
    .await
    .1;
    gitlab.answer(&format!("GET /api/v4/groups/11/wikis/{slug}"), 404, json!({}));
    gitlab.answer(CREATE, 201, page(slug, title, content));
    assert_eq!(deliver().await.done, 1);
    id(&created)
}

#[laravel::test(app = with_gitlab)]
async fn an_edit_is_sent_to_gitlab_and_an_edit_on_an_older_version_is_refused(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let page_id = synced_page(&app, &org, "Start", "Start", "alt").await;
    let edit =
        json!({ "space_id": org.space.id, "page_id": page_id, "title": "Start hier", "content": "neu", "version": 1 });
    let (status, changed) = doors::rest(&app, &org.lead, command("wiki.update"), &edit).await;
    assert_eq!(status, 202, "{changed}");
    assert_eq!(changed["version"], 2);
    assert_eq!(changed["sync_state"], "pending");
    assert_eq!(changed["content"], "neu");

    // A second editor who read version 1 does not overwrite version 2.
    let (status, refused) = doors::rest(&app, &org.lead, command("wiki.update"), &edit).await;
    assert_eq!(status, 409, "{refused}");

    gitlab.answer(
        "PUT /api/v4/groups/11/wikis/Start",
        200,
        page("Start-hier", "Start hier", "neu"),
    );
    assert_eq!(deliver().await.done, 1);
    let put: Vec<_> = gitlab
        .seen()
        .into_iter()
        .filter(|seen| seen.key.starts_with("PUT"))
        .collect();
    assert_eq!(
        put[0].body,
        json!({ "title": "Start hier", "content": "neu", "format": "markdown" })
    );
    let row = stored(page_id).await;
    assert_eq!(row.slug.as_deref(), Some("Start-hier"), "GitLab moved the page");
    assert_eq!((row.sync_state.as_str(), row.version), ("synced", 2));
    assert_eq!(entries(UPDATE_KIND).await.len(), 1);
}

#[laravel::test(app = with_gitlab)]
async fn an_older_delivery_sends_the_newest_text_and_never_brings_back_an_older_one(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let page_id = synced_page(&app, &org, "Plan", "Plan", "v1").await;
    for (content, version) in [("v2", 1), ("v3", 2)] {
        let edit = json!({ "space_id": org.space.id, "page_id": page_id, "content": content, "version": version });
        assert_eq!(doors::rest(&app, &org.lead, command("wiki.update"), &edit).await.0, 202);
    }
    gitlab.answer("PUT /api/v4/groups/11/wikis/Plan", 200, page("Plan", "Plan", "v3"));
    assert_eq!(deliver().await.done, 2);
    let bodies: Vec<Value> = gitlab
        .seen()
        .into_iter()
        .filter(|seen| seen.key.starts_with("PUT"))
        .map(|seen| seen.body["content"].clone())
        .collect();
    assert!(bodies.iter().all(|body| body == "v3"), "{bodies:?}");
    let row = stored(page_id).await;
    assert_eq!(
        (row.content.as_str(), row.version, row.sync_state.as_str()),
        ("v3", 3, "synced")
    );
}

#[laravel::test(app = with_gitlab)]
async fn pages_made_changed_and_deleted_in_gitlab_appear_in_the_platform_req_grd_07_1_6156(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let kept = synced_page(&app, &org, "Bleibt", "Bleibt", "a").await;
    let deleted = synced_page(&app, &org, "Weg", "Weg", "b").await;
    gitlab.answer(
        LIST,
        200,
        json!([
            page("Bleibt", "Bleibt", "in GitLab geändert"),
            page("Neu/Seite", "Neu/Seite", "aus GitLab")
        ]),
    );
    let (status, report) = doors::rest(
        &app,
        &org.lead,
        command("wiki.sync"),
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(status, 200, "{report}");
    assert_eq!(report, json!({ "read": 2, "created": 1, "changed": 1, "removed": 1 }));
    let row = stored(kept).await;
    assert_eq!((row.content.as_str(), row.version), ("in GitLab geändert", 2));
    assert!(WikiPage::find(deleted).await.expect("query").is_none());
    let new = WikiPage::first_where(WikiPage::slug.eq("Neu/Seite"))
        .await
        .expect("query")
        .expect("row");
    assert_eq!(
        (new.space_id, new.sync_state.as_str(), new.version),
        (org.space.id, "synced", 1)
    );

    // A second pull of the same wiki changes nothing.
    let (_, again) = doors::rest(
        &app,
        &org.lead,
        command("wiki.sync"),
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(again, json!({ "read": 2, "created": 0, "changed": 0, "removed": 0 }));
}

#[laravel::test(app = with_gitlab)]
async fn the_pull_leaves_a_waiting_change_alone_and_links_a_page_gitlab_has_already(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    let page_id = synced_page(&app, &org, "Mein", "Mein", "alt").await;
    let edit = json!({ "space_id": org.space.id, "page_id": page_id, "content": "meins", "version": 1 });
    assert_eq!(doors::rest(&app, &org.lead, command("wiki.update"), &edit).await.0, 202);
    // A new page whose creation reached GitLab, but not its answer.
    let created = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Unterwegs", "u"),
    )
    .await
    .1;
    gitlab.answer(
        LIST,
        200,
        json!([page("Mein", "Mein", "fremd"), page("Unterwegs", "Unterwegs", "u")]),
    );
    app::bundles::wiki::sync::pull(&org.space).await.expect("pull");
    let row = stored(page_id).await;
    assert_eq!((row.content.as_str(), row.sync_state.as_str()), ("meins", "pending"));
    let on_the_way = stored(id(&created)).await;
    assert_eq!(on_the_way.slug.as_deref(), Some("Unterwegs"));
    assert_eq!(
        WikiPage::query()
            .filter(WikiPage::space_id.eq(org.space.id))
            .count()
            .await
            .expect("count"),
        2
    );
}

#[laravel::test(app = with_gitlab)]
async fn the_scheduled_pull_reads_every_linked_space_whose_wiki_is_on(app: Application) {
    let gitlab = fake_gitlab::current();
    let org = org().await;
    gitlab.answer(LIST, 200, json!([page("home", "home", "Hallo")]));
    set_switch("wiki", org.space.id, false).await.expect("switch");
    app.job(PullWikis).await.assert_succeeded();
    assert!(
        gitlab.seen().iter().all(|seen| seen.key != LIST),
        "switched off: not read"
    );
    set_switch("wiki", org.space.id, true).await.expect("switch");
    app.job(PullWikis).await.assert_succeeded();
    assert_eq!(
        gitlab.seen().iter().filter(|seen| seen.key == LIST).count(),
        1,
        "the unlinked space is skipped"
    );
    let (_, wiki) = both(&app, &org.member, "wiki.index", &json!({ "space_id": org.space.id })).await;
    assert_eq!(wiki["pages"][0]["title"], "home");

    // GitLab refusing one wiki does not stop the job.
    gitlab.answer(LIST, 404, json!({}));
    app.job(PullWikis).await.assert_succeeded();
}

// Rights, doors and refusals.

#[laravel::test(app = with_gitlab)]
async fn only_holders_of_the_key_edit_and_hidden_spaces_stay_hidden(app: Application) {
    let org = org().await;
    let input = new_page(&org.space, "Seite", "x");
    for user in [&org.member, &org.above] {
        assert_eq!(doors::rest(&app, user, command("wiki.store"), &input).await.0, 403);
        assert_eq!(doors::tool(&app, user, command("wiki.store"), &input).await.0, 403);
        assert_eq!(
            both(&app, user, "wiki.index", &json!({ "space_id": org.space.id }))
                .await
                .0,
            200
        );
        assert_eq!(
            doors::rest(&app, user, command("wiki.sync"), &json!({ "space_id": org.space.id }))
                .await
                .0,
            403
        );
    }
    let created = doors::rest(&app, &org.lead, command("wiki.store"), &input).await.1;
    let show = json!({ "space_id": org.space.id, "page_id": id(&created) });
    let index = json!({ "space_id": org.space.id });
    for (name, input) in [("wiki.index", &index), ("wiki.show", &show)] {
        assert_eq!(both(&app, &org.stranger, name, input).await.0, 404, "{name}");
    }
    assert_eq!(
        doors::rest(&app, &org.stranger, command("wiki.store"), &input).await.0,
        404
    );
    let edit = json!({ "space_id": org.space.id, "page_id": id(&created), "content": "y", "version": 1 });
    assert_eq!(
        doors::rest(&app, &org.stranger, command("wiki.update"), &edit).await.0,
        404
    );
    assert_eq!(
        doors::rest(&app, &org.member, command("wiki.update"), &edit).await.0,
        403
    );
    app.get(format!("/wiki/spaces/{}", org.space.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
}

#[laravel::test(app = with_gitlab)]
async fn a_page_is_reached_only_through_its_own_space(app: Application) {
    let org = org().await;
    let created = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Intern", "x"),
    )
    .await
    .1;
    // The lead also sees the unlinked space; the page is not found through it.
    let through_other = json!({ "space_id": org.unlinked.id, "page_id": id(&created) });
    assert_eq!(both(&app, &org.lead, "wiki.show", &through_other).await.0, 404);
    let edit = json!({ "space_id": org.unlinked.id, "page_id": id(&created), "content": "y", "version": 1 });
    assert_eq!(doors::rest(&app, &org.lead, command("wiki.update"), &edit).await.0, 404);
    let unknown = json!({ "space_id": org.space.id, "page_id": id(&created) + 1000 });
    assert_eq!(both(&app, &org.lead, "wiki.show", &unknown).await.0, 404);
}

#[laravel::test(app = with_gitlab)]
async fn a_space_without_gitlab_group_has_an_empty_wiki_that_cannot_be_written(app: Application) {
    let org = org().await;
    let (status, wiki) = both(&app, &org.head, "wiki.index", &json!({ "space_id": org.unlinked.id })).await;
    assert_eq!(status, 200);
    assert_eq!(wiki["gitlab"], Value::Null);
    assert_eq!(wiki["pages"], json!([]));
    assert_eq!(wiki["can_edit"], true);
    let (status, refused) = doors::rest(
        &app,
        &org.head,
        command("wiki.store"),
        &new_page(&org.unlinked, "Seite", "x"),
    )
    .await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(
        doors::rest(
            &app,
            &org.head,
            command("wiki.sync"),
            &json!({ "space_id": org.unlinked.id })
        )
        .await
        .0,
        422
    );
}

#[laravel::test(app = with_gitlab)]
async fn bad_titles_large_texts_and_taken_titles_are_refused(app: Application) {
    let org = org().await;
    for title in ["", "   ", "a/../b", "/x", "a\u{7}b"] {
        let (status, body) = doors::rest(
            &app,
            &org.lead,
            command("wiki.store"),
            &new_page(&org.space, title, "x"),
        )
        .await;
        assert_eq!(status, 422, "{title:?}: {body}");
    }
    let large = "x".repeat(ulb_bundle_wiki::MAX_CONTENT + 1);
    assert_eq!(
        doors::rest(
            &app,
            &org.lead,
            command("wiki.store"),
            &new_page(&org.space, "Gross", &large)
        )
        .await
        .0,
        422
    );
    let first = doors::rest(
        &app,
        &org.lead,
        command("wiki.store"),
        &new_page(&org.space, "Gleich Name", "x"),
    )
    .await
    .1;
    // "Gleich-Name" is the slug GitLab gives "Gleich Name" too.
    for title in ["Gleich Name", "Gleich-Name"] {
        assert_eq!(
            doors::rest(
                &app,
                &org.lead,
                command("wiki.store"),
                &new_page(&org.space, title, "x")
            )
            .await
            .0,
            409,
            "{title}"
        );
    }
    // Not in GitLab yet: no change until it is.
    let edit = json!({ "space_id": org.space.id, "page_id": id(&first), "content": "y", "version": 1 });
    assert_eq!(doors::rest(&app, &org.lead, command("wiki.update"), &edit).await.0, 409);
    assert_eq!(WikiPage::query().count().await.expect("count"), 1);
}

#[laravel::test(app = with_gitlab)]
async fn an_unchanged_edit_changes_nothing_and_a_rename_onto_another_page_is_refused(app: Application) {
    let org = org().await;
    let first = synced_page(&app, &org, "Eins", "Eins", "1").await;
    synced_page(&app, &org, "Zwei", "Zwei", "2").await;
    let same = json!({ "space_id": org.space.id, "page_id": first, "title": "Eins", "content": "1", "version": 1 });
    let (status, body) = doors::rest(&app, &org.lead, command("wiki.update"), &same).await;
    assert_eq!(
        (status, body["version"].clone(), body["sync_state"].clone()),
        (202, json!(1), json!("synced"))
    );
    let onto = json!({ "space_id": org.space.id, "page_id": first, "title": "Zwei", "version": 1 });
    assert_eq!(doors::rest(&app, &org.lead, command("wiki.update"), &onto).await.0, 409);
    // An emptied text empties the page.
    let emptied = json!({ "space_id": org.space.id, "page_id": first, "content": "", "version": 1 });
    let (status, body) = doors::rest(&app, &org.lead, command("wiki.update"), &emptied).await;
    assert_eq!((status, body["content"].clone()), (202, json!("")));
    assert!(entries(UPDATE_KIND).await.len() == 1);
}

#[laravel::test(app = with_gitlab)]
async fn the_switch_hides_the_wiki_on_every_door(app: Application) {
    let org = org().await;
    set_switch("wiki", org.space.id, false).await.expect("switch");
    assert_eq!(
        doors::rest(&app, &org.lead, command("wiki.store"), &new_page(&org.space, "x", "x"))
            .await
            .0,
        403
    );
    app.get(format!("/wiki/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    // The space page shows no wiki slot.
    let (_, shown) = doors::rest(
        &app,
        &org.lead,
        command("spaces.show"),
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert!(!shown.to_string().contains("/wiki/spaces/"), "{shown}");
}

#[laravel::test(app = with_gitlab)]
async fn the_page_shows_the_wiki_with_its_first_page_open(app: Application) {
    let org = org().await;
    synced_page(&app, &org, "b Seite", "b-Seite", "B").await;
    let first = synced_page(&app, &org, "A Seite", "A-Seite", "Text von A").await;
    app.get(format!("/wiki/spaces/{}", org.space.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("wiki/Index")
        .equals("current.id", first)
        .equals("current.content", "Text von A")
        .equals("wiki.pages.1.title", "b Seite")
        .equals("wiki.can_edit", false)
        .equals("limits.title", 255);
    let other = app
        .get(format!("/wiki/spaces/{}?page={}", org.space.id, first + 1000))
        .acting_as(&org.member)
        .await;
    other.assert_not_found();
}

// The operator links a team to its GitLab group from the console (#35): the
// browser tests and an instance set up ahead of its GitLab need it.

#[laravel::test]
async fn without_gitlab_the_console_stores_a_link_unchecked(app: Application) {
    let org = org().await;
    let team = OrgUnit::find(org.unlinked.team_id).await.expect("query").expect("team");
    app.command_args(["gitlab:link", "Daten", "9002"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("--path");
    app.command_args(["gitlab:link", "Daten", "9002", "--path", "ulb-demo/daten"])
        .await
        .assert_successful()
        .assert_error_output_contains("stored unchecked");
    app.command_args(["gitlab:link", "Daten", "9002", "--path", "ulb-demo/daten"])
        .await
        .assert_successful()
        .assert_error_output_contains("already");
    let row = GitLabGroupLink::first_where(GitLabGroupLink::org_unit_id.eq(team.id))
        .await
        .expect("query")
        .expect("link");
    assert_eq!(
        (row.group_id, row.group_path.as_str(), row.level.as_str()),
        (9002, "ulb-demo/daten", "team")
    );
    // One link per unit: the department is linked to group 10 already.
    app.command_args(["gitlab:link", "IT", "9001", "--path", "ulb-demo", "--department"])
        .await
        .assert_exit_code(1);
    app.command_args(["gitlab:link", "Keine Einheit", "1", "--path", "x"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("Keine Einheit");
    // The linked team's wiki can be written now; GitLab gets it once configured.
    let (status, _) = doors::rest(
        &app,
        &org.head,
        command("wiki.store"),
        &new_page(&org.unlinked, "Start", "x"),
    )
    .await;
    assert_eq!(status, 201);
}

#[laravel::test(app = with_gitlab)]
async fn with_gitlab_the_console_checks_the_link_against_it(app: Application) {
    let org = org().await;
    let team = OrgUnit::find(org.unlinked.team_id).await.expect("query").expect("team");
    // Group 13 lies below a team group: no team of its own.
    app.command_args(["gitlab:link", "Daten", "13"])
        .await
        .assert_exit_code(1);
    app.command_args(["gitlab:link", "Daten", "12", "--path", "ignored"])
        .await
        .assert_successful()
        .assert_error_output_contains("ulb/it/data");
    let row = GitLabGroupLink::first_where(GitLabGroupLink::org_unit_id.eq(team.id))
        .await
        .expect("query")
        .expect("link");
    assert_eq!((row.group_path.as_str(), row.level.as_str()), ("ulb/it/data", "team"));
}
