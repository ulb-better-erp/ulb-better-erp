//! The chat as an installable app (CHT-11): own page and root view under `/chat-app`, a manifest whose
//! scope holds its start address, icons that exist, and a service worker served from the app's scope.

use app::models::User;
use laravel::testing::prelude::*;
use serde_json::Value;

fn manifest() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/public/chat-app/manifest.webmanifest"))
        .expect("the manifest is in public/chat-app");
    serde_json::from_str(&text).expect("the manifest is JSON")
}

// req: CHT-11.1
#[test]
fn the_manifest_makes_the_app_installable_in_its_own_window_with_its_own_start_address() {
    let manifest = manifest();
    let start = manifest["start_url"].as_str().unwrap();
    let scope = manifest["scope"].as_str().unwrap();
    assert_eq!(manifest["display"], "standalone", "own window");
    assert!(manifest["name"].as_str().is_some_and(|name| !name.is_empty()));
    assert_eq!(scope, "/chat-app/");
    // Scope matching is by path prefix: the start address must start with the scope, slash included.
    assert!(start.starts_with(scope), "the start address {start} lies inside the scope {scope}");
    // Installability in Chromium: a 192 and a 512 pixel PNG, every icon a real file.
    let icons = manifest["icons"].as_array().unwrap();
    for size in ["192x192", "512x512"] {
        assert!(
            icons.iter().any(|icon| icon["sizes"] == size && icon["type"] == "image/png"),
            "a {size} PNG icon"
        );
    }
    assert!(icons.iter().any(|icon| icon["purpose"] == "maskable"));
    for icon in icons {
        let src = icon["src"].as_str().unwrap();
        assert!(src.starts_with(scope), "{src} lies in the scope");
        let path = format!("{}/public{src}", env!("CARGO_MANIFEST_DIR"));
        assert!(std::fs::metadata(&path).is_ok_and(|file| file.len() > 0), "{path} exists");
    }
}

// req: CHT-11.1
#[laravel::test]
async fn the_static_files_of_the_app_are_served_to_a_signed_out_browser(app: Application) {
    // A browser fetches manifest, icons and worker without a session.
    app.get("/chat-app/manifest.webmanifest").await.assert_ok();
    app.get("/chat-app/icon-192.png").await.assert_ok();
    app.get("/chat-app/icon-512.png").await.assert_ok();
    app.get("/chat-app/offline.html").await.assert_ok().assert_see("Keine Verbindung");
    app.get("/chat-app/sw.js").await.assert_ok().assert_see("chat-app-code");
}

// req: CHT-11.3
#[laravel::test]
async fn signed_out_the_app_shows_only_the_sign_in_and_signed_in_it_opens_with_the_persons_rights(app: Application) {
    app.get("/chat-app/start").await.assert_redirect_to("/login");
    app.get("/chat-app").await.assert_redirect_to("/login");
    let user = User::factory().create().await.unwrap();
    app.get("/chat-app/start")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("chat-app/Show");
    // The short address leads to the start address inside the scope.
    app.get("/chat-app")
        .acting_as(&user)
        .await
        .assert_redirect_to("/chat-app/start");
}

// req: CHT-11.2
#[laravel::test]
async fn the_app_has_its_own_entry_and_does_not_load_the_platforms_pages(app: Application) {
    let user = User::factory().create().await.unwrap();
    let page = app.get("/chat-app/start").acting_as(&user).await;
    page.assert_ok();
    page.assert_see("rel=\"manifest\"").assert_see("/chat-app/manifest.webmanifest");
    // The own entry is loaded; the platform's entry is not.
    page.assert_see("chat-app-").assert_dont_see("assets/app-");
    // An ordinary page still uses the platform's root view.
    let home = app.get("/").acting_as(&user).await;
    home.assert_ok();
    home.assert_dont_see("rel=\"manifest\"");
}

