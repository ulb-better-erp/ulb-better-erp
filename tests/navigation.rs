//! No page that nobody can click to (found while recording the preview,
//! 2026-12-13: the ticket portal, the software catalog, the workflows and
//! the work item cards were only reachable by typing their address).
//! Generic over every views entry linked into the application: each `GET`
//! page without route parameters has a navigation entry (`NavEntry`) or is
//! linked by the shell itself; each page of one space (`{space_id}` alone)
//! is a slot of the space page; each page of one object
//! (`/tickets/{ticket_id}`) is linked from the client: the path before its
//! first parameter appears in a source file of `resources/js` (found the
//! same day: the document page with the approval panel had no link). Every
//! entry and slot must point at such a page.

use std::collections::BTreeSet;

use app::registry::{self, navigation};
use laravel::testing::prelude::*;

/// Pages the shell links itself (`resources/js/shell/*.tsx`), not through `NavEntry`.
const SHELL_LINKS: &[(&str, &str)] = &[
    ("/aenderungen", "ChangelogLink in Shell.tsx"),
    ("/barrierefreiheit", "AccessibilityLink.tsx"),
    ("/datenschutz", "LegalLinks.tsx"),
    ("/impressum", "LegalLinks.tsx"),
    (
        "/chat-app/start",
        "the chat column of Shell.tsx offers the chat as an app",
    ),
];

/// Pages without parameters that need no navigation entry, with the reason.
/// A known gap stays here only with its issue; a new page is never added to
/// make the test pass.
const NO_ENTRY: &[(&str, &str)] = &[
    ("/metrics", "Prometheus scrape endpoint behind a bearer token, no page"),
    (
        "/v4-flags",
        "review page of the V4 flags, no navigation entry yet (okf/architecture/zones.md)",
    ),
    (
        "/bi/builder",
        "linked from /bi and each dashboard page with `?space=` or `?dashboard=` (#414)",
    ),
    ("/bi/new-pipeline", "linked from /bi for authors of pipelines (#422)"),
];

/// Pages of one space that are no slot, with the page that links them.
const LINKED_FROM: &[(&str, &str)] = &[(
    "/ticket-text-blocks/{space_id}",
    "the desk queue /tickets/spaces/{space_id}",
)];

/// The client's source files, tests left out, as one text.
fn client_sources() -> String {
    fn walk(dir: &std::path::Path, text: &mut String) {
        for entry in std::fs::read_dir(dir).expect("resources/js") {
            let path = entry.expect("entry").path();
            let name = path.to_string_lossy();
            if path.is_dir() {
                if !name.ends_with("/build") {
                    walk(&path, text);
                }
            } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.") {
                text.push_str(&std::fs::read_to_string(&path).expect("source"));
            }
        }
    }
    let mut text = String::new();
    walk(std::path::Path::new("resources/js"), &mut text);
    text
}

/// Pages of one object without a link in the client, with the reason.
const NOT_LINKED: &[(&str, &str)] = &[];

/// Every page of one object is linked from the client: the path before
/// its first parameter, such as `/workflows/documents/`, is written in a
/// source file (a template literal or a string). A heuristic, but it fails
/// for a page whose prefix no file names.
#[laravel::test]
async fn every_object_page_is_linked_from_the_client(app: Application) {
    let sources = client_sources();
    let mut missing = Vec::new();
    let mut walked = 0;
    for (bundle, uri) in page_routes(&app) {
        let params = ulb_core::registry::path_params(&uri);
        if params.is_empty() || params == [ulb_core::registry::SPACE] {
            continue;
        }
        walked += 1;
        let prefix = &uri[..uri.find('{').expect("a parameter")];
        if !sources.contains(prefix) && !NOT_LINKED.iter().any(|(path, _)| *path == uri) {
            missing.push(format!("{bundle}: {uri} (no file names `{prefix}`)"));
        }
    }
    assert!(walked > 3, "the object pages are walked");
    assert!(
        missing.is_empty(),
        "object pages nobody links to:\n{}",
        missing.join("\n")
    );
}

/// The `GET` routes of every views entry: (bundle, uri).
fn page_routes(app: &Application) -> Vec<(&'static str, String)> {
    let mut pages = Vec::new();
    for views in registry::views() {
        for route in app.routes().iter().filter(|route| {
            route.methods.iter().any(|method| method == "GET")
                && ulb_core::registry::prefix_contains(views.prefix, &route.uri)
        }) {
            pages.push((views.bundle, route.uri.clone()));
        }
    }
    pages
}

#[laravel::test]
async fn every_page_is_reachable_by_a_click_req_ux_01_1_f299(app: Application) {
    let entries: BTreeSet<&str> = navigation::entries().iter().map(|entry| entry.path).collect();
    let slots: BTreeSet<String> = app::spaces::slot_claims().into_iter().map(|claim| claim.path).collect();
    let listed = |list: &[(&str, &str)], uri: &str| list.iter().any(|(path, _)| *path == uri);
    let mut missing = Vec::new();
    let mut walked = 0;
    for (bundle, uri) in page_routes(&app) {
        let params = ulb_core::registry::path_params(&uri);
        let reached = match params.as_slice() {
            [] => entries.contains(uri.as_str()) || listed(SHELL_LINKS, &uri) || listed(NO_ENTRY, &uri),
            [only] if *only == ulb_core::registry::SPACE => slots.contains(&uri) || listed(LINKED_FROM, &uri),
            _ => true,
        };
        walked += 1;
        if !reached {
            missing.push(format!("{bundle}: {uri}"));
        }
    }
    assert!(walked > 10, "the pages of the bundles are walked");
    assert!(
        missing.is_empty(),
        "pages nobody can click to; give each a `NavEntry` (no parameters) or a `SpaceSlot` (one space):\n{}",
        missing.join("\n")
    );
}

/// Every exemption still names a page, so a list entry cannot outlive its page.
#[laravel::test]
async fn every_exemption_names_a_page(app: Application) {
    let pages: BTreeSet<String> = page_routes(&app).into_iter().map(|(_, uri)| uri).collect();
    for (path, reason) in SHELL_LINKS.iter().chain(NO_ENTRY).chain(LINKED_FROM).chain(NOT_LINKED) {
        assert!(
            pages.contains(*path),
            "{path} ({reason}) is no page anymore: drop the line"
        );
    }
}

/// Every entry points at a page of its own bundle without parameters, has a
/// text and an icon the client knows.
#[laravel::test]
async fn every_navigation_entry_is_a_page_of_its_bundle(app: Application) {
    let icons = std::fs::read_to_string("resources/js/ui/Icon.tsx").expect("icons");
    let pages = page_routes(&app);
    let all = navigation::entries();
    assert!(all.len() >= 3, "the bundles register entries");
    let paths: BTreeSet<&str> = all.iter().map(|entry| entry.path).collect();
    assert_eq!(paths.len(), all.len(), "one entry per page");
    for entry in all {
        assert!(
            pages
                .iter()
                .any(|(bundle, uri)| *bundle == entry.bundle && uri == entry.path),
            "{}: no page of bundle `{}`",
            entry.path,
            entry.bundle
        );
        assert!(!entry.label.trim().is_empty(), "{}: empty text", entry.path);
        assert!(
            icons.contains(&format!("\n    {}: '", entry.icon)),
            "{}: icon `{}` is not in Icon.tsx",
            entry.path,
            entry.icon
        );
    }
}

/// The shared prop lists the entries of switched-on bundles only, and only for who is signed in.
#[laravel::test]
async fn the_navigation_prop_follows_the_instance_switch(app: Application) {
    let user = app::models::User::factory().create().await.unwrap();
    let hrefs = |entries: Vec<serde_json::Value>| -> Vec<String> {
        entries
            .iter()
            .filter_map(|entry| entry["href"].as_str().map(str::to_owned))
            .collect()
    };
    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .satisfies("navigation", |entries: Vec<serde_json::Value>| {
            let hrefs = hrefs(entries);
            ["/catalog", "/tickets", "/workflows"]
                .iter()
                .all(|path| hrefs.contains(&(*path).to_owned()))
        });
    registry::set_switch(app::bundles::software_catalog::KEY, 0, false)
        .await
        .unwrap();
    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .satisfies("navigation", |entries: Vec<serde_json::Value>| {
            let hrefs = hrefs(entries);
            !hrefs.contains(&"/catalog".to_owned()) && hrefs.contains(&"/tickets".to_owned())
        });
    app.get("/login")
        .await
        .assert_inertia()
        .satisfies("navigation", |entries: Vec<serde_json::Value>| entries.is_empty());
}
