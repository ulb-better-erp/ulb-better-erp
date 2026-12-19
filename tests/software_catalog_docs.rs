//! Bundle `software-catalog`, slice #340 (CAT-01): the TechDocs of an
//! entity, read from its GitLab project and shown as allow-listed
//! elements. The demo set brings the OPAC's docs as if read from the demo
//! project; the reading itself runs against the fake of
//! `tests/fake_gitlab`.

use app::bundles::software_catalog::sync::{READ, SourceRow, put_source};
use app::bundles::software_catalog::{CatalogDocSite, store_source};
use app::models::User;
use app::registry::Command;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_software_catalog::read_file;

mod doors;
mod fake_gitlab;

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

fn with_gitlab() -> Application {
    fake_gitlab::fresh(&[])
}

async fn demo(app: &Application) {
    let path = std::env::temp_dir().join(format!("ulb-docs-{}-{}", std::process::id(), laravel::now()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    let file = path.to_string_lossy().into_owned();
    app.command_args(["demo:seed", "--only", "software-catalog", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&path).unwrap();
}

/// The docs through REST and MCP, which must answer alike.
async fn docs(app: &Application, user: &User, reference: &str, page: Option<&str>) -> (u16, Value) {
    let (kind, rest) = reference.split_once(':').expect("ref");
    let (namespace, name) = rest.split_once('/').expect("ref");
    let mut input = json!({ "kind": kind, "namespace": namespace, "name": name });
    if let Some(page) = page {
        input["page"] = json!(page);
    }
    let rest = doors::rest(app, user, command("software_catalog.docs"), &input).await;
    let mcp = doors::tool(app, user, command("software_catalog.docs"), &input).await;
    assert_eq!(rest.0, mcp.0, "REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "REST and MCP alike");
    }
    rest
}

#[laravel::test]
async fn the_demo_docs_show_with_their_navigation_req_cat_01_1_8a8d(app: Application) {
    demo(&app).await;
    let user = User::factory().create().await.expect("account");
    let (status, body) = docs(&app, &user, "component:default/opac", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["kind"], "site");
    assert_eq!(body["site"]["name"], "OPAC-Handbuch");
    assert_eq!(body["site"]["docs_dir"], "docs");
    assert_eq!(
        body["site"]["nav"][1]["items"][1],
        json!({ "kind": "page", "title": "Störungen", "path": "betrieb/stoerungen.md" })
    );
    assert_eq!(body["page"]["title"], "OPAC-Handbuch");
    let text = body["page"].to_string();
    assert!(text.contains("\"image\":\"img/aufbau.png\""), "{text}");
    assert!(
        text.contains("{\"kind\":\"page\",\"path\":\"betrieb/stoerungen.md\",\"anchor\":\"erste-schritte\"}"),
        "{text}"
    );

    let (status, body) = docs(&app, &user, "component:default/opac", Some("betrieb/suchindex.md")).await;
    assert_eq!((status, body["page"]["title"].as_str()), (200, Some("Suchindex")));
    for missing in [
        "betrieb/fehlt.md",
        "../mkdocs.yml",
        "../../etc/passwd",
        "img/aufbau.png",
    ] {
        let (status, body) = docs(&app, &user, "component:default/opac", Some(missing)).await;
        assert_eq!(status, 404, "{missing}: {body}");
    }
    let (status, _) = docs(&app, &user, "api:default/katalog-rest", None).await;
    assert_eq!(status, 404, "an entity without the annotation has no docs");
}

/// Every demo entity that says it has docs opens them without GitLab: a
/// `dir:` reference the demo set brings no files for would be an error page
/// in every preview.
#[laravel::test]
async fn every_demo_entity_with_docs_opens_them(app: Application) {
    demo(&app).await;
    let user = User::factory().create().await.expect("account");
    let rows = app::bundles::software_catalog::CatalogEntity::query()
        .get()
        .await
        .expect("rows");
    let mut opened = Vec::new();
    for row in rows {
        let (kind, rest) = row.entity_ref.split_once(':').expect("ref");
        let (namespace, name) = rest.split_once('/').expect("ref");
        let input = json!({ "kind": kind, "namespace": namespace, "name": name });
        let (status, shown) = doors::rest(&app, &user, command("software_catalog.show"), &input).await;
        assert_eq!(status, 200, "{}: {shown}", row.entity_ref);
        if shown["has_docs"] == true {
            let (status, body) = docs(&app, &user, &row.entity_ref, None).await;
            assert_eq!(status, 200, "{}: {body}", row.entity_ref);
            opened.push(format!(
                "{} {}",
                row.entity_ref,
                body["kind"].as_str().unwrap_or_default()
            ));
        }
    }
    opened.sort();
    assert_eq!(
        opened,
        ["component:default/iiif-viewer link", "component:default/opac site"]
    );
}

#[laravel::test]
async fn a_picture_of_the_docs_is_served_inert(app: Application) {
    demo(&app).await;
    let user = User::factory().create().await.expect("account");
    let response = app
        .get("/catalog/component/default/opac/docs-pictures?path=img/aufbau.png")
        .acting_as(&user)
        .await;
    response
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header_contains("content-security-policy", "sandbox");
    for refused in [
        "../mkdocs.yml",
        "index.md",
        "img/fehlt.png",
        "../../docs/img/aufbau.png",
    ] {
        app.get(format!("/catalog/component/default/opac/docs-pictures?path={refused}"))
            .acting_as(&user)
            .await
            .assert_status(404);
    }
    app.get("/catalog/component/default/opac/docs?page=betrieb/suchindex.md")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("docs.page.title", json!("Suchindex"));
}

const FILE: &str = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: portal\n  annotations:\n    \
                    backstage.io/techdocs-ref: dir:handbuch\nspec:\n  type: website\n  lifecycle: production\n  owner: web\n";
const PAGE_BLOB: &str = "2222222222222222222222222222222222222222";

async fn portal() {
    store_source("gitlab:101", &read_file(FILE).expect("reads").entities)
        .await
        .expect("store");
    put_source(&SourceRow {
        source: "gitlab:101",
        project: Some(101),
        unit: None,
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
}

const TREE: &str = "GET /api/v4/projects/101/repository/tree?recursive=true&path=handbuch&per_page=100&page=1";

fn gitlab_has_docs() {
    let fake = fake_gitlab::current();
    fake.answer(
        TREE,
        200,
        json!([{ "id": PAGE_BLOB, "path": "handbuch/docs/index.md", "type": "blob" }]),
    );
    fake.answer(
        &format!("GET /api/v4/projects/101/repository/blobs/{PAGE_BLOB}"),
        200,
        json!({ "size": 9, "encoding": "base64", "content": "IyBQb3J0YWwK" }),
    );
}

fn asked(key: &str) -> usize {
    fake_gitlab::current()
        .seen()
        .iter()
        .filter(|seen| seen.key.starts_with(key))
        .count()
}

#[laravel::test(app = with_gitlab)]
async fn docs_are_read_from_gitlab_once_a_minute_and_pages_once_per_blob(app: Application) {
    portal().await;
    gitlab_has_docs();
    let user = User::factory().create().await.expect("account");
    let (status, body) = docs(&app, &user, "component:default/portal", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (body["page"]["title"].as_str(), body["stale"].as_bool()),
        (Some("Portal"), Some(false))
    );
    assert_eq!(
        body["site"]["name"], "portal",
        "without mkdocs.yml the entity names the site"
    );
    assert_eq!(asked(TREE), 1, "REST and MCP: the list is asked once a minute");
    assert_eq!(
        asked("GET /api/v4/projects/101/repository/blobs/"),
        1,
        "a blob is read once"
    );

    laravel::db::query!("UPDATE catalog_doc_sites SET read_at = read_at - interval '2 minutes'")
        .statement()
        .await
        .expect("age");
    assert_eq!(CatalogDocSite::query().count().await.expect("count"), 1);
    fake_gitlab::current().answer(TREE, 503, json!({}));
    let (status, body) = docs(&app, &user, "component:default/portal", None).await;
    assert_eq!(
        (status, body["stale"].as_bool()),
        (200, Some(true)),
        "GitLab away: the last list, marked"
    );
}

#[laravel::test(app = with_gitlab)]
async fn without_an_answer_and_without_a_list_the_docs_cannot_show(app: Application) {
    portal().await;
    let user = User::factory().create().await.expect("account");
    fake_gitlab::current().answer(TREE, 503, json!({}));
    let input = json!({ "kind": "component", "namespace": "default", "name": "portal" });
    let (status, body) = doors::rest(&app, &user, command("software_catalog.docs"), &input).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (502, Some("GitLab: GitLab answered 503")),
        "MCP answers a server error as such"
    );
}

#[laravel::test]
async fn a_prebuilt_site_is_linked_and_a_wrong_annotation_named_req_cat_01_2_3fb6(app: Application) {
    let user = User::factory().create().await.expect("account");
    for (name, annotation) in [("site", "url:https://docs.example.org/site"), ("kaputt", "dir:../raus")] {
        let text = FILE
            .replace("name: portal", &format!("name: {name}"))
            .replace("dir:handbuch", annotation);
        store_source(&format!("demo:{name}"), &read_file(&text).expect("reads").entities)
            .await
            .expect("store");
    }
    let (status, body) = docs(&app, &user, "component:default/site", None).await;
    assert_eq!(
        (status, body),
        (200, json!({ "kind": "link", "url": "https://docs.example.org/site" }))
    );
    let (status, body) = docs(&app, &user, "component:default/kaputt", None).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("`../raus` leaves the folder"))
    );
}

#[laravel::test]
async fn the_docs_of_an_entity_this_zone_does_not_admit_do_not_show(app: Application) {
    demo(&app).await;
    let user = User::factory().create().await.expect("account");
    let values = serde_json::Map::from_iter([("confidentiality_docs".to_owned(), json!("V3"))]);
    app::bundles::software_catalog::meta::store("component:default/opac", &values)
        .await
        .expect("class");
    let (status, _) = docs(&app, &user, "component:default/opac", None).await;
    assert_eq!(status, 404, "V3 docs only in zone V3");
    let shown = doors::rest(
        &app,
        &user,
        command("software_catalog.show"),
        &json!({ "kind": "component", "namespace": "default", "name": "opac" }),
    )
    .await;
    assert_eq!(
        (shown.0, shown.1["has_docs"].clone()),
        (200, json!(false)),
        "the entry stays (its code class is V2), without a docs link"
    );
    app.get("/catalog/component/default/opac/docs-pictures?path=img/aufbau.png")
        .acting_as(&user)
        .await
        .assert_status(404);
}

/// `files` (path below `handbuch/`, blob id, content) as the project's
/// docs folder in the fake GitLab.
fn gitlab_has(files: &[(&str, &str, &[u8])]) {
    let fake = fake_gitlab::current();
    let tree: Vec<Value> = files
        .iter()
        .map(|(path, id, _)| json!({ "id": id, "path": format!("handbuch/{path}"), "type": "blob" }))
        .collect();
    fake.answer(TREE, 200, json!(tree));
    for (_, id, content) in files {
        fake.answer(
            &format!("GET /api/v4/projects/101/repository/blobs/{id}"),
            200,
            json!({ "size": content.len(), "encoding": "base64", "content": ulb_bundle_software_catalog::docs::encode(content) }),
        );
    }
}

const MKDOCS: &[u8] =
    b"site_name: Portal\nnav:\n  - Betrieb:\n      - Start: betrieb/start.md\n  - Zweite: zweite.md\n";

#[laravel::test(app = with_gitlab)]
async fn without_an_index_the_first_page_of_the_navigation_opens(app: Application) {
    portal().await;
    gitlab_has(&[
        ("mkdocs.yml", "3333333333333333333333333333333333333333", MKDOCS),
        (
            "docs/zweite.md",
            "4444444444444444444444444444444444444444",
            b"# Zweite\n",
        ),
        (
            "docs/betrieb/start.md",
            "5555555555555555555555555555555555555555",
            b"# Start\n",
        ),
    ]);
    let user = User::factory().create().await.expect("account");
    let (status, body) = docs(&app, &user, "component:default/portal", None).await;
    assert_eq!((status, body["page"]["title"].as_str()), (200, Some("Start")), "{body}");
}

#[laravel::test(app = with_gitlab)]
async fn an_index_opens_first_whatever_the_navigation_names_first(app: Application) {
    portal().await;
    gitlab_has(&[
        ("mkdocs.yml", "3333333333333333333333333333333333333333", MKDOCS),
        (
            "docs/index.md",
            "6666666666666666666666666666666666666666",
            b"# Willkommen\n",
        ),
        (
            "docs/betrieb/start.md",
            "5555555555555555555555555555555555555555",
            b"# Start\n",
        ),
    ]);
    let user = User::factory().create().await.expect("account");
    let (status, body) = docs(&app, &user, "component:default/portal", None).await;
    assert_eq!(
        (status, body["page"]["title"].as_str()),
        (200, Some("Willkommen")),
        "{body}"
    );
}

#[laravel::test(app = with_gitlab)]
async fn the_file_list_is_fresh_for_exactly_one_minute(app: Application) {
    app.freeze_second();
    portal().await;
    gitlab_has_docs();
    let user = User::factory().create().await.expect("account");
    let start = laravel::now().timestamp().as_second();
    assert_eq!(docs(&app, &user, "component:default/portal", None).await.0, 200);
    app.travel_to(laravel::time::Timestamp::from_second(start + 59).expect("time"));
    assert_eq!(docs(&app, &user, "component:default/portal", None).await.0, 200);
    assert_eq!(asked(TREE), 1, "59 seconds later the list is still fresh");
    app.travel_to(laravel::time::Timestamp::from_second(start + 60).expect("time"));
    assert_eq!(docs(&app, &user, "component:default/portal", None).await.0, 200);
    assert_eq!(asked(TREE), 2, "after a minute the list is read again");
}

#[laravel::test(app = with_gitlab)]
async fn a_picture_of_up_to_two_mebibytes_is_served(app: Application) {
    portal().await;
    let most = vec![7_u8; 2 * 1024 * 1024];
    let over = vec![7_u8; 2 * 1024 * 1024 + 1];
    gitlab_has(&[
        (
            "docs/index.md",
            "6666666666666666666666666666666666666666",
            b"# Willkommen\n",
        ),
        ("docs/gross.png", "7777777777777777777777777777777777777777", &most),
        ("docs/zu-gross.png", "8888888888888888888888888888888888888888", &over),
    ]);
    let user = User::factory().create().await.expect("account");
    let response = app
        .get("/catalog/component/default/portal/docs-pictures?path=gross.png")
        .acting_as(&user)
        .await;
    response.assert_ok().assert_header("content-type", "image/png");
    app.get("/catalog/component/default/portal/docs-pictures?path=zu-gross.png")
        .acting_as(&user)
        .await
        .assert_status(502);
}
