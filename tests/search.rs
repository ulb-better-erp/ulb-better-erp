//! Search over records for the command palette and the search page (#285,
//! `okf/design/components/command-palette.md`). Generic over every registered source:
//! each bundle declares a source or why it has none, and over the whole
//! demo data no account finds a record it cannot open.

use std::collections::BTreeSet;

use app::models::User;
use app::registry::search::{self, HITS_PER_SOURCE, Hit, MIN_QUERY_CHARS, ranked, term};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod doors;

#[test]
fn every_bundle_declares_its_search() {
    let sources: Vec<&str> = search::sources().iter().map(|source| source.bundle).collect();
    let none: Vec<&str> = search::not_searchable().iter().map(|entry| entry.bundle).collect();
    let mut problems = Vec::new();
    for bundle in app::registry::bundles() {
        match (sources.contains(&bundle.key), none.contains(&bundle.key)) {
            (false, false) => problems.push(format!(
                "{}: register a `SearchSource` for its records or declare `NotSearchable` with the reason",
                bundle.key
            )),
            (true, true) => problems.push(format!("{}: has a source and `NotSearchable`", bundle.key)),
            _ => {}
        }
    }
    for entry in search::not_searchable() {
        if entry.reason.trim().is_empty() {
            problems.push(format!("{}: `NotSearchable` without a reason", entry.bundle));
        }
    }
    let known: Vec<&str> = app::registry::bundles().iter().map(|bundle| bundle.key).collect();
    for bundle in sources.iter().chain(&none) {
        if *bundle != ulb_core::registry::CORE && !known.contains(bundle) {
            problems.push(format!("{bundle}: no such bundle"));
        }
    }
    let groups: BTreeSet<&str> = search::sources().iter().map(|source| source.group).collect();
    if groups.len() != search::sources().len() {
        problems.push("two sources share a group heading".to_owned());
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_term_is_trimmed_cut_and_needs_two_characters() {
    assert_eq!(term("  a "), None);
    assert_eq!(term("ab"), Some("ab".to_owned()));
    assert_eq!(term(" Katalog "), Some("Katalog".to_owned()));
    assert_eq!(term(&"x".repeat(500)).map(|term| term.chars().count()), Some(200));
    assert_eq!(MIN_QUERY_CHARS, 2);
}

fn hit(title: &str, href: &str) -> Hit {
    Hit {
        title: title.to_owned(),
        href: href.to_owned(),
        space: None,
    }
}

#[test]
fn hits_that_start_with_the_term_come_first_and_are_capped() {
    let hits = vec![
        hit("Neuer Katalog", "/b"),
        hit("katalog alt", "/a"),
        hit("Katalog", "/a"),
    ];
    let titles: Vec<String> = ranked(hits, "Kat").into_iter().map(|hit| hit.title).collect();
    assert_eq!(titles, ["Katalog", "Neuer Katalog"], "same page once, prefix first");
    let many = (0..20).map(|n| hit(&format!("t{n:02}"), &format!("/{n}"))).collect();
    assert_eq!(ranked(many, "t").len(), HITS_PER_SOURCE);
}

fn password_file() -> String {
    let path = std::env::temp_dir().join(format!("ulb-search-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    path.to_string_lossy().into_owned()
}

/// Terms that, over the demo data, make every source find something
/// (checked below, so a change of the demo data cannot make this pass empty).
const TERMS: &[&str] = &["er", "an", "at", "ka", "ie", "ra", "op"];

/// What `user` finds for `q` through the command, REST door.
async fn found(app: &Application, user: &User, q: &str) -> Vec<(String, String)> {
    let command = app::registry::command("search.index").expect("registered");
    let (status, body) = doors::rest(app, user, command, &json!({ "q": q })).await;
    assert_eq!(status, 200, "{body}");
    body.as_array()
        .expect("groups")
        .iter()
        .flat_map(|group| {
            let name = group["group"].as_str().expect("group").to_owned();
            group["hits"]
                .as_array()
                .expect("hits")
                .iter()
                .map(move |hit: &Value| (name.clone(), hit["href"].as_str().expect("href").to_owned()))
        })
        .collect()
}

/// No hit the searcher cannot open: every account of the demo data and an
/// account outside every team search, and each hit's page opens for the
/// account that found it. Generic over the sources: one that skips its read
/// check, links a wrong page or leaks a hidden space fails here.
#[laravel::test]
async fn every_hit_opens_for_whoever_found_it(app: Application) {
    let file = password_file();
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    let outsider = User::factory().create().await.unwrap();
    let mut users = User::query().get().await.unwrap();
    users.retain(|user| user.disabled_at.is_none() && !user.account_kind().read_only());
    let mut groups_found = BTreeSet::new();
    let mut opened = BTreeSet::new();
    let mut failed = Vec::new();
    for user in &users {
        for q in TERMS {
            for (group, href) in found(&app, user, q).await {
                groups_found.insert(group);
                if !opened.insert((user.id, href.clone())) {
                    continue;
                }
                let status = app.get(&href).acting_as(user).await.status().as_u16();
                if status != 200 {
                    failed.push(format!("user {} found {href} ({q}), page answers {status}", user.id));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
    let all: BTreeSet<String> = search::sources().iter().map(|source| source.group.to_owned()).collect();
    let missing: Vec<&String> = all.difference(&groups_found).collect();
    assert!(
        missing.is_empty(),
        "sources that found nothing over the demo data with {TERMS:?}: {missing:?}; widen TERMS or the demo data"
    );
    let spaces = found(&app, &outsider, "er").await;
    assert!(
        spaces.iter().all(|(group, _)| group == "Software-Katalog"),
        "an account outside every team finds only what every account sees: {spaces:?}"
    );
}

#[laravel::test]
async fn the_search_page_shows_the_same_groups(app: Application) {
    let user = User::factory().create().await.unwrap();
    app.get("/search?q=x")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Search")
        .equals("query", "x")
        .equals("groups", json!([]));
}
