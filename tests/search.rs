//! Search over records for the command palette and the search page (#285,
//! `okf/design/components/command-palette.md`). Generic over every registered source:
//! each bundle declares a source or why it has none, and over the whole
//! demo data no account finds a record it cannot open.

use std::collections::BTreeSet;

use app::bundles::tickets::TicketDesk;
use app::models::User;
use app::registry::search::{self, Access, HITS_PER_SOURCE, Hit, MIN_QUERY_CHARS, kept, ranked, term};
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
        access: Access::Space,
        class: None,
    }
}

/// Hidden hits never take the places of visible ones: the filter runs
/// before the cut (found in review: 8 hidden hits that sort first left a
/// group empty).
#[test]
fn hidden_hits_are_dropped_before_the_cut() {
    let mut hits: Vec<Hit> = (0..HITS_PER_SOURCE)
        .map(|n| Hit {
            space: Some(99),
            ..hit(&format!("a hidden {n}"), &format!("/h/{n}"))
        })
        .collect();
    hits.extend((0..4).map(|n| Hit {
        space: Some(1),
        ..hit(&format!("b shown {n}"), &format!("/s/{n}"))
    }));
    let shown = kept(hits, |hit| hit.space == Some(1), "a");
    assert_eq!(shown.len(), 4);
    assert!(shown.iter().all(|hit| hit.space == Some(1)));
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

fn password_file(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-search-{name}-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    path.to_string_lossy().into_owned()
}

/// Terms that, over the demo data, make every source find something
/// (checked below, so a change of the demo data cannot make this pass empty).
const TERMS: &[&str] = &["er", "an", "at", "ka", "ie", "ra", "op"];

/// What `user` finds for `q` through the command, REST door: group, link
/// and title of each hit.
async fn found(app: &Application, user: &User, q: &str) -> Vec<(String, String, String)> {
    let command = app::registry::command("search.index").expect("registered");
    let (status, body) = doors::rest(app, user, command, &json!({ "q": q })).await;
    assert_eq!(status, 200, "{body}");
    body.as_array()
        .expect("groups")
        .iter()
        .flat_map(|group| {
            let name = group["group"].as_str().expect("group").to_owned();
            group["hits"].as_array().expect("hits").iter().map(move |hit: &Value| {
                (
                    name.clone(),
                    hit["href"].as_str().expect("href").to_owned(),
                    hit["title"].as_str().expect("title").to_owned(),
                )
            })
        })
        .collect()
}

/// No hit the searcher cannot open: every account of the demo data and an
/// account outside every team search, and each hit's page opens for the
/// account that found it. Generic over the sources: one that skips its read
/// check, links a wrong page or leaks a hidden space fails here.
#[laravel::test]
async fn every_hit_opens_for_whoever_found_it(app: Application) {
    let file = password_file("every-hit");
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
            for (group, href, title) in found(&app, user, q).await {
                // A source matches by title (the catalog also by name, which
                // its link holds), never everything of a space.
                if !title.to_lowercase().contains(q) && !href.to_lowercase().contains(q) {
                    failed.push(format!("user {} found {href} `{title}` for `{q}`", user.id));
                }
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
        spaces.iter().all(|(group, _, _)| group == "Software-Katalog"),
        "an account outside every team finds only what every account sees: {spaces:?}"
    );
}

/// A requester outside the desk's team finds the ticket they wrote (found
/// in review: the core dropped it as a hit of a space they do not see), and
/// nobody else outside the team does.
#[laravel::test]
async fn a_requester_finds_their_own_ticket_at_another_teams_desk(app: Application) {
    let file = password_file("requester");
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    let desk = TicketDesk::first_where(TicketDesk::open.eq(true))
        .await
        .unwrap()
        .expect("an open demo desk");
    let requester = User::factory().create().await.unwrap();
    let other = User::factory().create().await.unwrap();
    let store = app::registry::command("tickets.store").expect("registered");
    let subject = format!("Palettenprobe {}", std::process::id());
    let (status, body) = doors::rest(
        &app,
        &requester,
        store,
        &json!({ "desk_id": desk.id, "subject": subject, "body": "Bitte prüfen." }),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let mine = found(&app, &requester, "Palettenprobe").await;
    assert_eq!(mine.len(), 1, "{mine:?}");
    app.get(&mine[0].1).acting_as(&requester).await.assert_ok();
    assert!(found(&app, &other, "Palettenprobe").await.is_empty());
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

/// A team with its space and a member who sees only that space.
async fn one_team() -> (app::org::OrgUnit, User) {
    use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
    use laravel::model::create;
    let kind = create!(OrgUnitKind {
        key: "team",
        label: "Team",
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: None::<u64>,
        kind_id: kind.id,
        name: "Organisation"
    })
    .await
    .unwrap();
    let team = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind.id,
        name: "Team Suche"
    })
    .await
    .unwrap();
    create!(app::spaces::Space {
        team_id: team.id,
        name: "Suche",
        class: "V2"
    })
    .await
    .unwrap();
    let member = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: team.id,
        user_id: member.id
    })
    .await
    .unwrap();
    (team, member)
}

/// The work-item source reads enough candidates that a title starting with
/// the term ranks first although ten newer items only contain it, and the
/// hit names the item's own space.
#[laravel::test]
async fn work_items_rank_from_enough_candidates(app: Application) {
    use app::bundles::gitlab_sync::models::WorkItem;
    let (team, member) = one_team().await;
    let mut issue = 9000_u64;
    let mut add = async |title: String| {
        issue += 1;
        laravel::model::create!(WorkItem {
            org_unit_id: team.id,
            gitlab_project_id: 101,
            gitlab_issue_id: Some(issue),
            gitlab_iid: Some(issue),
            title: title,
            state: "opened",
            web_url: None::<String>,
            gitlab_updated_at: None,
            sync_state: "synced"
        })
        .await
        .unwrap()
    };
    let first = add("Rangprobe vorn".to_owned()).await;
    for n in 0..10 {
        add(format!("Mit Rangprobe {n}")).await;
    }
    let hits = found(&app, &member, "Rangprobe").await;
    assert_eq!(hits.len(), HITS_PER_SOURCE, "{hits:?}");
    assert_eq!(hits[0].1, format!("/work-items/{}", first.id), "{hits:?}");
}

/// A catalog entity is found by its name also when its title differs.
#[laravel::test]
async fn a_catalog_entity_is_found_by_name(app: Application) {
    use app::bundles::software_catalog::store_source;
    let file = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: namensprobe\n  title: Webauftritt\nspec:\n  type: website\n  lifecycle: production\n  owner: web\n";
    let read = ulb_bundle_software_catalog::read_file(file).expect("reads");
    store_source("gitlab:4711", &read.entities).await.expect("store");
    let user = User::factory().create().await.unwrap();
    let hits = found(&app, &user, "namensprobe").await;
    assert_eq!(
        hits.iter()
            .map(|(_, href, title)| (href.as_str(), title.as_str()))
            .collect::<Vec<_>>(),
        [("/catalog/component/default/namensprobe", "Webauftritt")]
    );
}
