//! Bundle `software-catalog`, slice #339 (CAT-03): a change of an entity
//! asked for in the platform becomes, through the outbox, a branch, one
//! commit and a merge request in the GitLab project the entity was read
//! from. GitLab is the fake of `tests/fake_gitlab`, one per test; the
//! repeated delivery is tested against the same requests in the crate
//! (`change_tests.rs`).

use app::bundles::software_catalog::CatalogChange;
use app::bundles::software_catalog::change::{MERGED, OPENED, PENDING, PER_HOUR};
use app::bundles::software_catalog::store_source;
use app::bundles::software_catalog::sync::{READ, SourceRow, put_source};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_software_catalog::read_file;

mod doors;
mod fake_gitlab;

const FILE: &str = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: portal\n  title: Webportal\n\
                    spec:\n  type: website\n  lifecycle: production\n  owner: web\n";
const SHA: &str = "5f1c3a0b9d7e2468ac13579bdf02468ace13579b";

/// Standard base64 with padding, as GitLab sends a blob.
fn base64(text: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let bytes = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * index)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn with_gitlab() -> Application {
    fake_gitlab::fresh(&[])
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

async fn unit(parent: Option<&OrgUnit>, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: format!("unit-{}", name.to_lowercase()),
        label: name,
        isolated: false,
        owns_services: false
    })
    .await
    .expect("kind");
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

/// Team Web below the root; its lead holds `software_catalog.manage`.
struct Org {
    lead: User,
    member: User,
}

/// The portal read from project 101 of team Web (or from no project).
async fn org(from_gitlab: bool) -> Org {
    let root = unit(None, "Organisation").await;
    let web = unit(Some(&root), "Web").await;
    let lead = join(&web).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, web.id)
        .await
        .expect("role");
    let source = if from_gitlab { "gitlab:101" } else { "demo" };
    store_source(source, &read_file(FILE).expect("reads").entities)
        .await
        .expect("store");
    put_source(&SourceRow {
        source,
        project: from_gitlab.then_some(101),
        unit: Some(web.id),
        path: "ulb/it/web/portal",
        web_url: Some("https://git.example.test/ulb/it/web/portal"),
        state: READ,
        blob: None,
        problem: None,
        refused: &[],
        conflicts: &[],
    })
    .await
    .expect("source");
    Org {
        member: join(&web).await,
        lead,
    }
}

fn at() -> Value {
    json!({ "kind": "component", "namespace": "default", "name": "portal" })
}

fn input(fields: Value) -> Value {
    json!({ "kind": "component", "namespace": "default", "name": "portal", "fields": fields })
}

async fn change(app: &Application, user: &User, fields: Value, mcp: bool) -> (u16, Value) {
    let command = command("software_catalog.change");
    if mcp {
        doors::tool(app, user, command, &input(fields)).await
    } else {
        doors::rest(app, user, command, &input(fields)).await
    }
}

/// GitLab's answers for change `number` of the portal in project 101.
fn gitlab_takes(number: u64) {
    let fake = fake_gitlab::current();
    fake.answer(
        &format!(
            "GET /api/v4/projects/101/merge_requests?state=all&source_branch=catalog%2Fportal-{number}&per_page=100&page=1"
        ),
        200,
        json!([]),
    );
    fake.answer("GET /api/v4/projects/101", 200, json!({ "default_branch": "main" }));
    fake.answer(
        "GET /api/v4/projects/101/repository/tree?per_page=100&page=1",
        200,
        json!([{ "id": SHA, "name": "catalog-info.yaml", "type": "blob" }]),
    );
    fake.answer(
        &format!("GET /api/v4/projects/101/repository/blobs/{SHA}"),
        200,
        json!({ "size": FILE.len(), "encoding": "base64", "content": base64(FILE), "sha": SHA }),
    );
    fake.answer(
        "POST /api/v4/projects/101/repository/commits",
        201,
        json!({ "id": SHA }),
    );
    fake.answer(
        "POST /api/v4/projects/101/merge_requests",
        201,
        json!({ "iid": 4, "state": "opened", "description": format!("<!-- ulb:CAT-{number} -->"),
                "web_url": "https://git.example.test/ulb/it/web/portal/-/merge_requests/4" }),
    );
}

fn writes(key: &str) -> Vec<Value> {
    fake_gitlab::current()
        .seen()
        .into_iter()
        .filter(|seen| seen.key == key)
        .map(|seen| seen.body)
        .collect()
}

#[laravel::test(app = with_gitlab)]
async fn a_change_becomes_one_merge_request_through_the_outbox_req_cat_03_1_ac4b(app: Application) {
    let org = org(true).await;
    let (status, body) = change(
        &app,
        &org.lead,
        json!({ "metadata.title": "Webportal der ULB", "spec.dependsOn": ["resource:suchindex"] }),
        false,
    )
    .await;
    assert_eq!(status, 202, "{body}");
    assert_eq!(body["state"], PENDING);
    let number = body["number"].as_u64().expect("number");
    assert!(
        writes("POST /api/v4/projects/101/repository/commits").is_empty(),
        "nothing before the outbox"
    );

    gitlab_takes(number);
    assert_eq!(app::outbox::deliver_due(10).await.expect("delivery").done, 1);
    let commits = writes("POST /api/v4/projects/101/repository/commits");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0]["start_branch"], "main");
    assert_eq!(commits[0]["branch"], format!("catalog/portal-{number}"));
    let content = commits[0]["actions"][0]["content"].as_str().expect("content");
    let committed = read_file(content).expect("the committed file reads").entities;
    assert_eq!(committed[0].text("metadata.title"), Some("Webportal der ULB"));
    assert_eq!(
        committed[0].document["spec"]["dependsOn"],
        json!(["resource:suchindex"])
    );
    let opened = writes("POST /api/v4/projects/101/merge_requests");
    assert_eq!(opened.len(), 1);
    let text = opened[0]["description"].as_str().unwrap_or_default();
    assert!(
        text.contains(&org.lead.name),
        "the merge request names who asked: {text}"
    );
    assert_eq!(
        app::outbox::deliver_due(10).await.expect("delivery").done,
        0,
        "delivered once"
    );

    let row = CatalogChange::find(number).await.expect("query").expect("row");
    assert_eq!((row.state.as_str(), row.merge_request_iid), (OPENED, Some(4)));
    let (status, shown) = doors::rest(&app, &org.member, command("software_catalog.show"), &at()).await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(
        shown["changes"][0],
        json!({ "number": number, "state": "opened", "problem": null,
                "url": "https://git.example.test/ulb/it/web/portal/-/merge_requests/4" })
    );
    assert_eq!(
        shown["title"], "Webportal",
        "the catalog changes only when GitLab merges"
    );
}

#[laravel::test(app = with_gitlab)]
async fn the_merge_request_state_follows_gitlab(app: Application) {
    let org = org(true).await;
    let (_, body) = change(&app, &org.lead, json!({ "metadata.title": "Neu" }), true).await;
    let number = body["number"].as_u64().expect("number");
    gitlab_takes(number);
    app::outbox::deliver_due(10).await.expect("delivery");
    let fake = fake_gitlab::current();
    fake.answer(
        "GET /api/v4/projects/101/merge_requests/4",
        200,
        json!({ "iid": 4, "state": "merged", "web_url": "https://git.example.test/x/-/merge_requests/4" }),
    );
    let http = app::bundles::gitlab_sync::settings::connect().expect("configured").1;
    assert_eq!(
        app::bundles::software_catalog::change::refresh(&http)
            .await
            .expect("refresh"),
        1
    );
    let row = CatalogChange::find(number).await.expect("query").expect("row");
    assert_eq!(row.state, MERGED);
    assert_eq!(
        app::bundles::software_catalog::change::refresh(&http)
            .await
            .expect("refresh"),
        0,
        "merged stays"
    );
}

#[laravel::test(app = with_gitlab)]
async fn gitlab_refusing_for_good_marks_the_change_failed_and_a_busy_gitlab_is_asked_again(app: Application) {
    let org = org(true).await;
    let (_, body) = change(&app, &org.lead, json!({ "metadata.title": "Neu" }), false).await;
    let number = body["number"].as_u64().expect("number");
    gitlab_takes(number);
    let fake = fake_gitlab::current();
    fake.answer("POST /api/v4/projects/101/repository/commits", 503, json!({}));
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!((report.done, report.retrying), (0, 1));
    let row = CatalogChange::find(number).await.expect("query").expect("row");
    assert_eq!(row.state, PENDING, "a busy GitLab: the outbox asks again");

    let (_, body) = change(&app, &org.lead, json!({ "metadata.title": "Anders" }), false).await;
    let second = body["number"].as_u64().expect("number");
    gitlab_takes(second);
    fake.answer("GET /api/v4/projects/101", 200, json!({ "default_branch": null }));
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!(report.failed, 1, "{report:?}");
    let row = CatalogChange::find(second).await.expect("query").expect("row");
    assert_eq!(
        (row.state.as_str(), row.problem.as_deref()),
        (
            "failed",
            Some("GitLab answered unexpectedly: project 101 has no default branch")
        )
    );
}

#[laravel::test(app = with_gitlab)]
async fn only_who_manages_the_owning_team_asks_for_a_change_on_every_door(app: Application) {
    let org = org(true).await;
    for mcp in [false, true] {
        let (status, body) = change(&app, &org.member, json!({ "metadata.title": "x" }), mcp).await;
        assert_eq!(
            (status, body["message"].as_str()),
            (403, Some("needs software_catalog.manage on the owning team")),
            "mcp {mcp}"
        );
    }
    let response = app
        .get("/catalog/component/default/portal")
        .acting_as(&org.member)
        .await;
    let page = response.assert_ok().assert_inertia();
    assert_eq!(
        page.prop("change_form").cloned(),
        Some(Value::Null),
        "no form without the key"
    );
    let response = app.get("/catalog/component/default/portal").acting_as(&org.lead).await;
    let page = response.assert_ok().assert_inertia();
    let form = page.prop("change_form").cloned().unwrap_or_default();
    let owner = form["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|field| field["path"] == "spec.owner")
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        owner,
        json!({ "path": "spec.owner", "shape": "ref", "default_kind": "group", "kinds": ["group", "user"],
                "required": true, "value": "web" })
    );
    assert_eq!(CatalogChange::query().count().await.expect("count"), 0);
}

#[laravel::test(app = with_gitlab)]
async fn a_change_that_cannot_be_made_is_refused_with_its_reason(app: Application) {
    let org = org(true).await;
    let cases = [
        (
            json!({ "metadata.title": "Webportal" }),
            422,
            "the edit changes nothing",
        ),
        (json!({ "spec.owner": "" }), 422, "spec.owner: is required"),
        (
            json!({ "metadata.name": "anders" }),
            422,
            "metadata.name: is not edited here",
        ),
        (json!("Titel"), 422, "Das Feld „fields“ muss ein Objekt sein."),
    ];
    for (fields, status, message) in cases {
        let (got, body) = change(&app, &org.lead, fields.clone(), false).await;
        assert_eq!((got, body["message"].as_str()), (status, Some(message)), "{fields}");
    }
    assert_eq!(
        CatalogChange::query().count().await.expect("count"),
        0,
        "nothing recorded"
    );
}

#[laravel::test(app = with_gitlab)]
async fn an_entity_not_read_from_gitlab_is_not_changed_here(app: Application) {
    let org = org(false).await;
    let (status, body) = change(&app, &org.lead, json!({ "metadata.title": "x" }), false).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .starts_with("the entity is not read from a GitLab project")
    );
    let (_, shown) = doors::rest(&app, &org.lead, command("software_catalog.show"), &at()).await;
    assert_eq!(shown["may_change"], false);
}

#[laravel::test(app = with_gitlab)]
async fn changes_are_limited_per_account_and_hour(app: Application) {
    let org = org(true).await;
    for index in 0..PER_HOUR {
        let (status, body) = change(
            &app,
            &org.lead,
            json!({ "metadata.title": format!("Titel {index}") }),
            false,
        )
        .await;
        assert_eq!(status, 202, "{body}");
    }
    let (status, body) = change(&app, &org.lead, json!({ "metadata.title": "Einer zu viel" }), false).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (429, Some("at most 20 catalog changes per hour"))
    );
}

#[laravel::test]
async fn without_gitlab_a_change_waits_and_a_lost_one_is_dropped(app: Application) {
    let org = org(true).await;
    let (status, body) = change(&app, &org.lead, json!({ "metadata.title": "Neu" }), false).await;
    assert_eq!(status, 202, "{body}");
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!(report.retrying, 1, "GitLab may be configured later");
    let number = body["number"].as_u64().expect("number");
    CatalogChange::query()
        .filter(CatalogChange::id.eq(number))
        .delete()
        .await
        .expect("delete");
    app::outbox::record(
        app::bundles::software_catalog::change::KIND,
        "test:lost",
        &json!({ "change": number }),
    )
    .await
    .expect("record");
    app::outbox::record(
        app::bundles::software_catalog::change::KIND,
        "test:bad",
        &json!({ "x": 1 }),
    )
    .await
    .expect("record");
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!(
        report.failed, 2,
        "a lost change and a bad payload fail at once: {report:?}"
    );
}

/// A write over MCP carries every class of its service, not only the data
/// class: a change request of a service with V3 docs is held for a door
/// cleared up to V2, also when the data class is V2 (CLS-01, #369). (V3
/// code hides the entry in zone N, so it would answer 404 first.)
#[laravel::test(app = with_gitlab)]
async fn the_mcp_door_asks_for_no_change_of_a_service_with_a_class_above_it(app: Application) {
    let org = org(true).await;
    let mut values = serde_json::Map::new();
    values.insert("confidentiality_data".to_owned(), json!("V2"));
    values.insert("confidentiality_code".to_owned(), json!("V2"));
    values.insert("confidentiality_docs".to_owned(), json!("V3"));
    app::bundles::software_catalog::meta::store("component:default/portal", &values)
        .await
        .expect("store");
    let (status, body) = change(&app, &org.lead, json!({ "metadata.title": "Neu" }), true).await;
    assert_eq!(status, 403, "{body}");
    assert!(body.to_string().contains("held"), "{body}");
}
