//! The production start is refused when the session cookie would not be
//! `Secure` on a public host (#204); the rule's cases are unit tests in
//! `crates/core/src/secure_cookie_tests.rs`.

use laravel::testing::prelude::*;

/// A production application without `refresh_database`, which refuses to
/// run outside `testing`; the start checks run before any database access.
fn production(url: &str) -> laravel::foundation::ApplicationBuilder {
    app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("APP_ENV", "production"),
        ("APP_DEBUG", "false"),
        ("APP_URL", url),
        ("AUTH_LOCAL_ACCOUNTS", "false"),
        // A public production start needs the identity provider (#270).
        ("OIDC_AUTHORIZE_URL", "https://idp.example.test/authorize"),
        ("OIDC_TOKEN_URL", "https://idp.example.test/token"),
        ("OIDC_USERINFO_URL", "https://idp.example.test/userinfo"),
        ("OIDC_CLIENT_ID", "platform"),
        ("OIDC_CLIENT_SECRET", "test-secret"),
        // A public production start needs the privacy notice and the imprint (#271).
        (
            "LEGAL_PRIVACY_PATH",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/legal/datenschutz.txt"),
        ),
        (
            "LEGAL_IMPRINT_PATH",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/legal/impressum.txt"),
        ),
        ("CACHE_STORE", "memory"),
        ("FEATURE_STORE", "memory"),
        ("INERTIA_SSR", "false"),
        ("OTEL_SDK_DISABLED", "true"),
        ("SESSION_DRIVER", "memory"),
    ])
}

#[test]
#[should_panic(expected = "set APP_URL to an https:// address or SESSION_SECURE_COOKIE=true")]
fn production_on_a_public_http_address_stops_the_start() {
    let _app = production("http://erp.example.test").create();
}

#[test]
#[should_panic(expected = "SESSION_SECURE_COOKIE=true")]
fn an_explicitly_insecure_cookie_stops_the_production_start() {
    let _app = production("https://erp.example.test")
        .with_env("SESSION_SECURE_COOKIE", "false")
        .create();
}

fn production_on_https() -> Application {
    production("https://erp.example.test").create()
}

#[laravel::test(app = production_on_https)]
async fn production_on_https_starts_with_a_secure_cookie(app: Application) {
    let response = app.get("/login").await;
    response.assert_ok();
    let cookies: Vec<String> = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().expect("ascii").to_owned())
        .collect();
    assert!(!cookies.is_empty(), "no cookies");
    assert!(cookies.iter().all(|cookie| cookie.contains("; Secure")), "{cookies:?}");
}

#[test]
fn production_on_loopback_http_still_starts() {
    let _app = production("http://localhost:8000").create();
}

#[test]
fn production_on_public_http_with_secure_cookie_starts() {
    let _app = production("http://erp.example.test")
        .with_env("SESSION_SECURE_COOKIE", "true")
        .create();
}

#[test]
#[should_panic(expected = "without a sign-in: set OIDC_AUTHORIZE_URL")]
fn production_on_a_public_address_without_a_sign_in_stops_the_start() {
    let _app = production("https://erp.example.test")
        .with_env("OIDC_CLIENT_ID", "")
        .create();
}

#[test]
#[should_panic(expected = "without privacy notice or imprint: LEGAL_IMPRINT_PATH must")]
fn production_on_a_public_address_without_an_imprint_stops_the_start() {
    let _app = production("https://erp.example.test")
        .with_env("LEGAL_IMPRINT_PATH", "/nonexistent/impressum.txt")
        .create();
}
