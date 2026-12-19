//! Bundle `software-catalog` (#336, CAT-02, CAT-05): entities in
//! Backstage's format stored per source and shown through the pages, REST
//! and MCP alike. The pure rules (YAML limits, validation, relations, what
//! a page shows) are tested in `crates/bundles/software-catalog/src/`;
//! these tests check the store and the doors.

mod doors;

use app::bundles::software_catalog::{CatalogEntity, Stored, store_source};
use app::models::User;
use app::registry;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_bundle_software_catalog::{DEMO, Entity, read_file};

fn demo() -> Vec<Entity> {
    read_file(DEMO).expect("the demo catalog reads").entities
}

fn component(name: &str, title: &str) -> Entity {
    let text = format!(
        "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: \"{name}\"\n  title: {title}\n\
         spec:\n  type: service\n  lifecycle: production\n  owner: katalogdienste\n"
    );
    let read = read_file(&text).expect("readable");
    assert_eq!(read.problems, []);
    read.entities[0].clone()
}

fn refs(stored: &[String]) -> Vec<&str> {
    stored.iter().map(String::as_str).collect()
}

#[laravel::test]
async fn the_list_shows_the_catalog_with_filters_and_facets(app: Application) -> laravel::Result<()> {
    store_source("demo", &demo()).await?;
    let user = User::factory().create().await?;
    let all = app.get("/api/catalog").acting_as(&user).await.assert_ok().json();
    assert_eq!(all["total"], 14);
    assert_eq!(all["entities"].as_array().map(Vec::len), Some(14));
    assert_eq!(all["entities"][0]["ref"], "domain:default/digitale-sammlungen");
    assert_eq!(
        all["facets"]["kinds"],
        json!(["api", "component", "domain", "resource", "system"])
    );
    let apis = app
        .get("/api/catalog?kind=api&part_of=system:default/katalogsuche")
        .acting_as(&user)
        .await
        .json();
    let names: Vec<&str> = apis["entities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["name"].as_str())
        .collect();
    assert_eq!(names, ["katalog-rest", "oai-pmh"]);
    let found = app.get("/api/catalog?q=nachts").acting_as(&user).await.json();
    assert_eq!(found["entities"][0]["ref"], "component:default/harvester");
    assert_eq!(found["entities"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[laravel::test]
async fn an_entity_shows_its_relations_from_both_ends_req_cat_05_1_4bde(app: Application) -> laravel::Result<()> {
    store_source("demo", &demo()).await?;
    let user = User::factory().create().await?;
    let index = app
        .get("/api/catalog/resource/default/suchindex")
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    assert_eq!(index["title"], "Suchindex");
    let relations: Vec<(String, String)> = index["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            (
                r["relation"].as_str().unwrap_or_default().to_owned(),
                r["target"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    assert!(relations.contains(&(
        "dependencyOf".to_owned(),
        "component:default/katalog-backend".to_owned()
    )));
    assert!(relations.contains(&("dependencyOf".to_owned(), "component:default/harvester".to_owned())));
    assert!(relations.contains(&("partOf".to_owned(), "system:default/katalogsuche".to_owned())));
    assert!(
        index["yaml"]
            .as_str()
            .unwrap_or_default()
            .starts_with("apiVersion: backstage.io/v1alpha1\nkind: Resource\n")
    );
    // Case does not matter, as in Backstage.
    app.get("/api/catalog/Resource/DEFAULT/Suchindex")
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/api/catalog/resource/default/gibtsnicht")
        .acting_as(&user)
        .await
        .assert_not_found();
    Ok(())
}

/// A path value of digits arrives as a number (`rest_input`): a name such
/// as `2024` must still be found, through every door.
#[laravel::test]
async fn names_of_digits_are_found_like_any_other(app: Application) -> laravel::Result<()> {
    store_source("test", &[component("2024", "Jahresbericht")]).await?;
    let user = User::factory().create().await?;
    let shown = app
        .get("/api/catalog/component/default/2024")
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    assert_eq!(shown["title"], "Jahresbericht");
    let command = registry::command("software_catalog.show").or_abort(500)?;
    let input = json!({ "kind": "component", "namespace": "default", "name": 2024 });
    assert_eq!(doors::tool(&app, &user, command, &input).await.0, 200);
    app.get("/catalog/component/default/2024")
        .acting_as(&user)
        .await
        .assert_ok();
    let found = app.get("/api/catalog?q=2024").acting_as(&user).await.json();
    assert_eq!(found["entities"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[laravel::test]
async fn a_source_replaces_its_own_entities_and_never_takes_another_ones(_app: Application) -> laravel::Result<()> {
    let first = store_source("repo-a", &[component("opac", "OPAC"), component("index", "Index")]).await?;
    assert_eq!(
        refs(&first.stored),
        ["component:default/opac", "component:default/index"]
    );
    // Another source claims the same reference: the first stays (Backstage).
    let other = store_source("repo-b", &[component("opac", "Fremd"), component("eigen", "Eigen")]).await?;
    assert_eq!(refs(&other.conflicts), ["component:default/opac"]);
    assert_eq!(refs(&other.stored), ["component:default/eigen"]);
    // The same source changes one, drops the other, and lists one twice.
    let again = store_source("repo-a", &[component("opac", "Neu"), component("OPAC", "Doppelt")]).await?;
    assert_eq!(
        again,
        Stored {
            stored: vec!["component:default/opac".to_owned()],
            conflicts: vec!["component:default/opac".to_owned()],
            removed: vec!["component:default/index".to_owned()],
        }
    );
    let rows = CatalogEntity::query().get().await?;
    let mut found: Vec<(String, String, Value)> = rows
        .into_iter()
        .map(|row| (row.entity_ref, row.source, row.document.0["metadata"]["title"].clone()))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            (
                "component:default/eigen".to_owned(),
                "repo-b".to_owned(),
                json!("Eigen")
            ),
            ("component:default/opac".to_owned(), "repo-a".to_owned(), json!("Neu")),
        ]
    );
    // An empty content removes the source's entities.
    assert_eq!(
        refs(&store_source("repo-b", &[]).await?.removed),
        ["component:default/eigen"]
    );
    Ok(())
}

#[laravel::test]
async fn mcp_answers_like_rest(app: Application) -> laravel::Result<()> {
    store_source("demo", &demo()).await?;
    let user = User::factory().create().await?;
    let cases = [
        ("software_catalog.index", json!({ "kind": "component", "q": "web" })),
        ("software_catalog.index", json!({})),
        (
            "software_catalog.show",
            json!({ "kind": "component", "namespace": "default", "name": "opac" }),
        ),
        (
            "software_catalog.show",
            json!({ "kind": "component", "namespace": "default", "name": "fehlt" }),
        ),
    ];
    for (name, input) in cases {
        let command = registry::command(name).or_abort(500)?;
        let rest = doors::rest(&app, &user, command, &input).await;
        let mcp = doors::tool(&app, &user, command, &input).await;
        if rest.0 == 404 {
            assert_eq!(mcp.0, 404, "{name} {input}");
        } else {
            assert_eq!(rest, mcp, "{name} {input}");
        }
    }
    Ok(())
}

#[laravel::test]
async fn the_pages_show_the_list_and_one_entity(app: Application) -> laravel::Result<()> {
    store_source("demo", &demo()).await?;
    let user = User::factory().create().await?;
    app.get("/catalog?kind=system")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("catalog/Index")
        .equals("listing.total", 14)
        .equals("listing.entities.0.ref", "system:default/katalogsuche")
        .equals("filter.kind", "system");
    app.get("/catalog/component/default/opac")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("catalog/Show")
        .equals("entity.title", "OPAC")
        .equals("entity.links.0.url", "https://katalog.example.test");
    app.get("/catalog/component/default/fehlt")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/catalog").await.assert_redirect();
    Ok(())
}
