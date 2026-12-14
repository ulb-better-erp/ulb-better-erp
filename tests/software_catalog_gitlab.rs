//! Bundle `software-catalog`, slice #337 (CAT-02): the catalog read from
//! the `catalog-info.yaml` of the projects of linked teams. GitLab is the
//! fake of `tests/fake_gitlab`, one per test, serving gitlab-sync's
//! recorded structure (teams Web with projects 101 and 102, Data with 103)
//! and the catalog's recorded files (101 valid, 102 no YAML, 103 none),
//! the same answers the crate's contract tests use.

use app::bundles::gitlab_sync::models::GitLabGroupLink;
use app::bundles::software_catalog::sync::SyncCatalog;
use app::bundles::software_catalog::{CatalogEntity, CatalogSource};
use app::models::User;
use app::org::OrgUnit;
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod admission;
mod doors;
mod fake_gitlab;

const CATALOG: &str = "crates/bundles/software-catalog/recorded/catalog.json";
const VALID: &str = "5f1c3a0b9d7e2468ac13579bdf02468ace13579b";
const PORTAL: &str = "component:default/portal";

fn with_gitlab() -> Application {
    fake_gitlab::fresh(&["healthy", CATALOG])
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

fn tree(project: u64) -> String {
    format!("GET /api/v4/projects/{project}/repository/tree?per_page=100&page=1")
}

fn file_entry(id: &str) -> Value {
    json!([{ "id": id, "name": "catalog-info.yaml", "type": "blob", "path": "catalog-info.yaml", "mode": "100644" }])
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

async fn link(unit: &OrgUnit, group: u64, path: &str, level: &str) -> GitLabGroupLink {
    create!(GitLabGroupLink {
        org_unit_id: unit.id,
        group_id: group,
        group_path: path,
        level: level
    })
    .await
    .expect("link")
}

/// The department IT linked to `ulb/it`, its teams Web (group 11) and
/// Daten (group 12); the link of Web.
async fn org() -> GitLabGroupLink {
    let root = admission::root().await;
    let department = unit(&root, "IT").await;
    let web = unit(&department, "Web").await;
    let data = unit(&department, "Daten").await;
    link(&department, 10, "ulb/it", "department").await;
    link(&data, 12, "ulb/it/data", "team").await;
    link(&web, 11, "ulb/it/web", "team").await
}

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

async fn sync(app: &Application, operator: &User) -> Value {
    let (status, report) = doors::rest(app, operator, command("software_catalog.sync"), &json!({})).await;
    assert_eq!(status, 200, "{report}");
    report
}

async fn show(app: &Application, user: &User, reference: &str) -> Value {
    let (kind, rest) = reference.split_once(':').expect("ref");
    let (namespace, name) = rest.split_once('/').expect("ref");
    let input = json!({ "kind": kind, "namespace": namespace, "name": name });
    let rest = doors::rest(app, user, command("software_catalog.show"), &input).await;
    let mcp = doors::tool(app, user, command("software_catalog.show"), &input).await;
    assert_eq!(rest, mcp, "REST and MCP alike");
    assert_eq!(rest.0, 200, "{}", rest.1);
    rest.1
}

async fn listing(app: &Application, user: &User) -> Value {
    let rest = doors::rest(app, user, command("software_catalog.index"), &json!({})).await;
    let mcp = doors::tool(app, user, command("software_catalog.index"), &json!({})).await;
    assert_eq!(rest, mcp, "REST and MCP alike");
    rest.1
}

fn refs(listing: &Value) -> Vec<String> {
    listing["entities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entity| entity["ref"].as_str().map(str::to_owned))
        .collect()
}

fn blob_requests(gitlab: &fake_gitlab::FakeGitLab) -> usize {
    gitlab
        .seen()
        .iter()
        .filter(|seen| seen.key.contains("/repository/blobs/"))
        .count()
}

// req: GRD-01.3, CAT-02.2
#[laravel::test(app = with_gitlab)]
async fn three_projects_give_their_entities_and_problems(app: Application) {
    org().await;
    let operator = operator().await;
    let report = sync(&app, &operator).await;
    assert_eq!(
        report,
        json!({ "projects": 3, "read": 1, "unchanged": 0, "missing": 1, "broken": 1, "gone": 0, "merge_requests": 0, "failed": [] })
    );
    let reader = admission::member().await;
    let list = listing(&app, &reader).await;
    assert_eq!(
        refs(&list),
        ["system:default/auftritt", PORTAL, "resource:default/portal-db"]
    );
    let sources = list["sources"].as_array().expect("sources");
    assert_eq!(
        sources.len(),
        2,
        "the broken file and the refused document: {sources:?}"
    );
    let broken = &sources[1];
    assert_eq!(
        (
            broken["path"].as_str(),
            broken["state"].as_str(),
            broken["team"].as_str()
        ),
        (Some("ulb/it/web/tools/cli"), Some("broken"), Some("Web"))
    );
    assert!(
        broken["problem"]
            .as_str()
            .is_some_and(|problem| problem.contains("line"))
    );
    let portal_source = &sources[0];
    assert_eq!(portal_source["path"], "ulb/it/web/portal");
    assert_eq!(portal_source["refused"].as_array().map(Vec::len), Some(1));
    assert!(
        portal_source["refused"][0]
            .as_str()
            .is_some_and(|text| text.starts_with("document 4: "))
    );

    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(portal["orphan"], false);
    assert_eq!(portal["origin"]["team"], "Web");
    assert_eq!(
        portal["origin"]["web_url"],
        "https://git.example.test/ulb/it/web/portal"
    );
    assert_eq!(
        portal["annotations"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|pair| pair[0] == "backstage.io/edit-url")
            .map(|pair| pair[1].clone()),
        Some(json!(
            "https://git.example.test/ulb/it/web/portal/-/edit/HEAD/catalog-info.yaml"
        ))
    );
    assert_eq!(
        portal["file_url"],
        "https://git.example.test/ulb/it/web/portal/-/blob/HEAD/catalog-info.yaml"
    );
}

#[laravel::test(app = with_gitlab)]
async fn an_unchanged_file_is_not_read_again(app: Application) {
    let gitlab = fake_gitlab::current();
    org().await;
    let operator = operator().await;
    sync(&app, &operator).await;
    assert_eq!(blob_requests(&gitlab), 2, "the valid and the broken file");
    let before = CatalogEntity::query().get().await.expect("rows");
    let report = sync(&app, &operator).await;
    assert_eq!(
        (report["unchanged"].as_u64(), report["read"].as_u64()),
        (Some(2), Some(0))
    );
    assert_eq!(blob_requests(&gitlab), 2, "no blob asked for again");
    let after = CatalogEntity::query().get().await.expect("rows");
    assert_eq!(
        before.iter().map(|row| row.updated_at).collect::<Vec<_>>(),
        after.iter().map(|row| row.updated_at).collect::<Vec<_>>(),
        "nothing stored again"
    );
}

#[laravel::test(app = with_gitlab)]
async fn a_removed_file_orphans_its_entities_until_it_is_back(app: Application) {
    let gitlab = fake_gitlab::current();
    org().await;
    let operator = operator().await;
    let reader = admission::member().await;
    sync(&app, &operator).await;

    gitlab.answer(&tree(101), 200, json!([]));
    assert_eq!(sync(&app, &operator).await["missing"], 2);
    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(portal["orphan"], true, "kept, as an orphan");
    assert_eq!(portal["origin"]["state"], "missing");
    assert_eq!(
        portal["origin"]["problem"],
        "catalog-info.yaml is no longer at the top of the default branch"
    );
    assert_eq!(refs(&listing(&app, &reader).await).len(), 3, "the entities stay");

    gitlab.answer(&tree(101), 200, file_entry(VALID));
    assert_eq!(sync(&app, &operator).await["read"], 1, "read again once back");
    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(
        (portal["orphan"].clone(), portal["origin"]["state"].clone()),
        (json!(false), json!("read"))
    );
}

#[laravel::test(app = with_gitlab)]
async fn a_broken_file_and_a_project_that_left_orphan_too(app: Application) {
    let gitlab = fake_gitlab::current();
    let web = org().await;
    let operator = operator().await;
    let reader = admission::member().await;
    sync(&app, &operator).await;

    let broken = "1111111111111111111111111111111111111111";
    gitlab.answer(&tree(101), 200, file_entry(broken));
    gitlab.answer(
        &format!("GET /api/v4/projects/101/repository/blobs/{broken}"),
        200,
        json!({ "size": 4, "encoding": "base64", "content": "YTogWw==", "sha": broken }),
    );
    assert_eq!(
        sync(&app, &operator).await["broken"],
        1,
        "the other broken file is unchanged"
    );
    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(
        (portal["orphan"].clone(), portal["origin"]["state"].clone()),
        (json!(true), json!("broken"))
    );

    gitlab.answer(&tree(101), 200, file_entry(VALID));
    sync(&app, &operator).await;
    GitLabGroupLink::query()
        .filter(GitLabGroupLink::id.eq(web.id))
        .delete()
        .await
        .expect("unlink");
    let report = sync(&app, &operator).await;
    assert_eq!(
        (report["projects"].as_u64(), report["gone"].as_u64()),
        (Some(1), Some(2))
    );
    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(
        (portal["orphan"].clone(), portal["origin"]["state"].clone()),
        (json!(true), json!("gone"))
    );
    assert_eq!(sync(&app, &operator).await["gone"], 0, "marked once");
}

#[laravel::test(app = with_gitlab)]
async fn the_first_source_keeps_a_reference_both_show_the_conflict(app: Application) {
    let gitlab = fake_gitlab::current();
    org().await;
    let operator = operator().await;
    let reader = admission::member().await;
    sync(&app, &operator).await;

    let copy = "2222222222222222222222222222222222222222";
    // A component `portal` titled "Kopie", owned by `daten`.
    let content = "YXBpVmVyc2lvbjogYmFja3N0YWdlLmlvL3YxYWxwaGExCmtpbmQ6IENvbXBvbmVudAptZXRhZGF0YToKICBuYW1lOiBwb3J0YWwKICB0aXRsZTogS29waWUKc3BlYzoKICB0eXBlOiB3ZWJzaXRlCiAgbGlmZWN5Y2xlOiBleHBlcmltZW50YWwKICBvd25lcjogZGF0ZW4K";
    gitlab.answer(&tree(103), 200, file_entry(copy));
    gitlab.answer(
        &format!("GET /api/v4/projects/103/repository/blobs/{copy}"),
        200,
        json!({ "size": 153, "encoding": "base64", "content": content, "sha": copy }),
    );
    sync(&app, &operator).await;
    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(portal["title"], "Webportal", "the first stays");
    assert_eq!(portal["conflicts_with"], json!(["ulb/it/data/catalog"]));
    let list = listing(&app, &reader).await;
    let data = list["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|source| source["path"] == "ulb/it/data/catalog")
        .expect("the second source is listed");
    assert_eq!(data["conflicts"], json!([PORTAL]));

    assert_eq!(blob_requests(&gitlab), 3);
    sync(&app, &operator).await;
    assert_eq!(blob_requests(&gitlab), 4, "a file with a conflict is read each time");
    gitlab.answer(&tree(101), 200, json!([]));
    sync(&app, &operator).await;
    let portal = show(&app, &reader, PORTAL).await;
    assert_eq!(
        (portal["orphan"].clone(), portal["title"].clone()),
        (json!(true), json!("Webportal")),
        "an orphan still holds its reference, as in Backstage"
    );
}

#[laravel::test]
async fn reading_needs_the_operator_and_a_gitlab(app: Application) {
    let operator = operator().await;
    let lead = admission::lead().await;
    let sync = command("software_catalog.sync");
    assert_eq!(doors::rest(&app, &lead, sync, &json!({})).await.0, 403);
    assert_eq!(doors::tool(&app, &lead, sync, &json!({})).await.0, 403);
    let (status, body) = doors::tool(&app, &operator, sync, &json!({})).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("GitLab is not configured"))
    );
    app.job(SyncCatalog).await.assert_succeeded();
    assert_eq!(CatalogSource::query().get().await.expect("sources").len(), 0);
}

#[laravel::test(app = with_gitlab)]
async fn the_scheduled_read_runs_while_the_bundle_is_on(app: Application) {
    org().await;
    app::registry::set_switch("software-catalog", 0, false)
        .await
        .expect("switch");
    app.job(SyncCatalog).await.assert_succeeded();
    assert_eq!(
        CatalogEntity::query().get().await.expect("rows").len(),
        0,
        "switched off"
    );
    app::registry::set_switch("software-catalog", 0, true)
        .await
        .expect("switch");
    app.job(SyncCatalog).await.assert_succeeded();
    assert_eq!(CatalogEntity::query().get().await.expect("rows").len(), 3);
}
