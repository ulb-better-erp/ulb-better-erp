//! Zone V3 of the two zones (#16, okf/architecture/zones.md): the network
//! filter, the admission by `zones.v3.enter` (#158), the second factor once
//! per session, the band and the link back to zone N. Only the V3 build
//! compiles these tests: `cargo test --features zone-v3 --test zones_v3`.
#![cfg(feature = "zone-v3")]

mod admission;
mod artifact_classes_v3;
mod pages;

use app::models::User;
use app::zones::{SESSION_KEY, ZoneSecondFactor, enrol};
use laravel::testing::prelude::*;
use serde_json::json;
use ulb_core::zone::{Secret, step_at};

const OUTSIDE: [u8; 4] = [203, 0, 113, 7];
const INSIDE: [u8; 4] = [127, 0, 0, 1];

/// A person admitted to zone V3 (member of the root with the key).
async fn staff() -> User {
    admission::admitted().await
}

/// The code of the current time step.
fn code(secret: &Secret) -> String {
    let now = u64::try_from(laravel::now().timestamp().as_second()).expect("after 1970");
    format!("{:06}", secret.code(step_at(now)))
}

/// A code of a step far from now, so it is wrong.
fn wrong(secret: &Secret) -> String {
    format!("{:06}", secret.code(7))
}

fn session_with_pass(user: &User) -> serde_json::Value {
    json!({ "zone_v3": { "factor_user": user.id } })
}

#[test]
fn this_build_is_zone_v3_and_the_session_key_is_nested() {
    assert_eq!(app::zones::ZONE, ulb_core::Zone::V3);
    assert_eq!(SESSION_KEY, "zone_v3.factor_user");
}

#[laravel::test]
async fn every_address_outside_the_networks_is_refused(app: Application) {
    let user = staff().await;
    for path in ["/login", "/", "/zone/second-factor", "/api/org/units", "/no-such-page"] {
        app.get(path).with_ip(OUTSIDE).await.assert_forbidden();
        app.get(path)
            .acting_as(&user)
            .with_session(session_with_pass(&user))
            .with_ip(OUTSIDE)
            .await
            .assert_forbidden();
    }
    app.post("/mcp")
        .acting_as(&user)
        .with_ip(OUTSIDE)
        .await
        .assert_forbidden();
    app.post("/login")
        .form([("email", "a@example.test"), ("password", "x")])
        .with_ip(OUTSIDE)
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn the_health_check_answers_everyone(app: Application) {
    app.get("/up").with_ip(OUTSIDE).await.assert_ok();
}

#[laravel::test]
async fn the_sign_in_page_shows_the_band_inside_the_networks(app: Application) {
    app.get("/login")
        .with_ip(INSIDE)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("zone", "v3")
        .equals("zoneLink", serde_json::Value::Null);
}

/// Every page of the V3 build shows the band (#122, Z1): as guest (sign-in,
/// error page), signed in before the second factor (its page) and after it
/// (the shell pages). A new page route is checked without touching this test.
#[laravel::test]
async fn every_page_shows_the_band(app: Application) {
    let user = staff().await;
    let visitors = [
        pages::Visitor::guest(),
        pages::Visitor::signed_in(&user, json!({})),
        pages::Visitor::signed_in(&user, session_with_pass(&user)),
    ];
    let zones = pages::zone_of_every_page(&app, &visitors).await;
    pages::assert_every_page_in_zone(
        &zones,
        &[
            "/login",
            "/zone/second-factor",
            "/",
            "/assigned",
            "/search",
            "/spaces/1",
            pages::MISSING,
        ],
        "v3",
    );
}

#[laravel::test]
async fn a_signed_in_person_is_asked_for_the_second_factor(app: Application) {
    let user = staff().await;
    for path in ["/", "/assigned", "/spaces/1"] {
        app.get(path)
            .acting_as(&user)
            .await
            .assert_redirect_to("/zone/second-factor");
    }
    app.get("/api/org/units").acting_as(&user).await.assert_forbidden();
    app.post("/mcp").acting_as(&user).await.assert_forbidden();
    app.post("/logout").acting_as(&user).await.assert_redirect();
    // Policy violation reports arrive before the factor, from guests too (#272).
    let report = serde_json::json!({ "csp-report": { "blocked-uri": "inline" } });
    assert_eq!(
        app.post("/csp-reports")
            .acting_as(&user)
            .json(report.clone())
            .await
            .status(),
        204
    );
    assert_eq!(app.post("/csp-reports").json(report).await.status(), 204);
}

#[laravel::test]
async fn the_page_says_whether_an_operator_enrolled_the_person(app: Application) {
    let user = staff().await;
    app.get("/zone/second-factor")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("zones/SecondFactor")
        .equals("enrolled", false)
        .equals("zone", "v3");
    enrol(user.id).await.expect("enrol");
    app.get("/zone/second-factor")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("enrolled", true);
}

#[laravel::test]
async fn without_enrolment_no_code_passes(app: Application) {
    let user = staff().await;
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", "123456")])
        .await
        .assert_invalid(&["code"]);
}

#[laravel::test]
async fn the_right_code_opens_the_zone_for_this_session(app: Application) {
    app.freeze_second();
    let user = staff().await;
    let secret = enrol(user.id).await.expect("enrol");
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", wrong(&secret).as_str())])
        .await
        .assert_invalid_messages(&[("code", app::zones::WRONG)]);

    let passed = app
        .post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", code(&secret).as_str())])
        .await;
    passed.assert_redirect_to("/").assert_session_has(SESSION_KEY, user.id);

    app.get("/")
        .acting_as(&user)
        .with_cookies_from(&passed)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("zone", "v3")
        .equals("zoneLink", "http://localhost:8000");
    app.get("/zone/second-factor")
        .acting_as(&user)
        .with_cookies_from(&passed)
        .await
        .assert_redirect_to("/");
}

#[laravel::test]
async fn a_code_works_only_once(app: Application) {
    app.freeze_second();
    let user = staff().await;
    let secret = enrol(user.id).await.expect("enrol");
    let code = code(&secret);
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", code.as_str())])
        .await
        .assert_redirect_to("/");
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", code.as_str())])
        .await
        .assert_invalid(&["code"]);
}

/// The same code sent twice at once opens the zone once (#599): the step
/// is consumed by one conditional write, not read and then written.
#[laravel::test]
async fn a_code_sent_twice_at_once_works_only_once(app: Application) {
    app.freeze_second();
    let user = staff().await;
    let secret = enrol(user.id).await.expect("enrol");
    let code = code(&secret);
    let requests = (0..2).map(|_| {
        app.post("/zone/second-factor")
            .acting_as(&user)
            .form([("code", code.as_str())])
            .into_future()
    });
    let passed = app::testing::at_once(requests)
        .await
        .iter()
        .filter(|response| {
            response.status() == 302
                && response
                    .headers()
                    .get("location")
                    .is_some_and(|to| !to.as_bytes().ends_with(b"/zone/second-factor"))
        })
        .count();
    assert_eq!(passed, 1, "a code sent twice at once passed {passed} times");
}

/// Parallel wrong codes get no more tries than five in a row would (#599).
#[laravel::test]
async fn parallel_guesses_get_no_more_tries_than_the_limit(app: Application) {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = staff().await;
    let secret = enrol(user.id).await.expect("enrol");
    let wrong = wrong(&secret);
    let requests = (0..20).map(|_| {
        app.post("/zone/second-factor")
            .acting_as(&user)
            .form([("code", wrong.as_str())])
            .into_future()
    });
    let tried = app::testing::at_once(requests)
        .await
        .iter()
        .filter(|response| response.status() != 429)
        .count();
    assert!(tried <= 5, "{tried} of 20 parallel codes were tried, at most 5 may be");
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", code(&secret).as_str())])
        .await
        .assert_too_many_requests();
}

#[laravel::test]
async fn the_pass_of_one_person_does_not_count_for_another(app: Application) {
    let (first, second) = (staff().await, staff().await);
    app.get("/")
        .acting_as(&second)
        .with_session(session_with_pass(&first))
        .await
        .assert_redirect_to("/zone/second-factor");
    app.get("/")
        .acting_as(&first)
        .with_session(session_with_pass(&first))
        .await
        .assert_ok();
}

#[laravel::test]
async fn guessing_is_limited_to_five_codes_a_minute(app: Application) {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = staff().await;
    let secret = enrol(user.id).await.expect("enrol");
    for _ in 0..5 {
        app.post("/zone/second-factor")
            .acting_as(&user)
            .form([("code", wrong(&secret).as_str())])
            .await
            .assert_invalid(&["code"]);
    }
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", code(&secret).as_str())])
        .await
        .assert_too_many_requests();
}

#[laravel::test]
async fn the_operator_enrols_and_renews_with_the_console(app: Application) {
    let user = staff().await;
    app.command_args(["zone:second-factor", &user.email.to_uppercase()])
        .await
        .assert_successful()
        .assert_output_contains("otpauth://totp/ULB%20ERP%20V3:")
        .assert_output_contains("Secret: ");
    let first = ZoneSecondFactor::first_where(ZoneSecondFactor::user_id.eq(user.id))
        .await
        .expect("query")
        .expect("enrolled");
    app.command_args(["zone:second-factor", &user.email])
        .await
        .assert_successful();
    let renewed = ZoneSecondFactor::first_where(ZoneSecondFactor::user_id.eq(user.id))
        .await
        .expect("query")
        .expect("enrolled");
    assert_eq!(first.id, renewed.id);
    assert_ne!(*first.secret, *renewed.secret);
    app.command_args(["zone:second-factor", "nobody@example.test"])
        .await
        .assert_failed()
        .assert_error_output_contains("No account");
}

#[laravel::test]
async fn the_secret_is_stored_encrypted(app: Application) {
    let user = staff().await;
    let secret = enrol(user.id).await.expect("enrol");
    app.assert_database_missing("zone_second_factors", json!({ "secret": secret.to_base32() }))
        .await;
    app.assert_database_has("zone_second_factors", json!({ "user_id": user.id }))
        .await;
}

#[test]
#[should_panic(expected = "zone V3 needs `ZONE_V3_ALLOWED_IPS`")]
fn zone_v3_does_not_start_without_its_networks() {
    let _app = app::testing::configure().with_env("ZONE_V3_ALLOWED_IPS", "").create();
}

#[test]
#[should_panic(expected = "admits every address")]
fn zone_v3_does_not_start_open_to_every_address() {
    let _app = app::testing::configure()
        .with_env("ZONE_V3_ALLOWED_IPS", "0.0.0.0/0")
        .create();
}

#[test]
#[should_panic(expected = "`ZONE_V3_URL` belongs to zone N, not to zone V3")]
fn zone_v3_holds_no_setting_of_zone_n() {
    let _app = app::testing::configure()
        .with_env("ZONE_V3_URL", "https://v3.example.test")
        .create();
}

// --- Admission by the key zones.v3.enter (#158)

#[laravel::test]
async fn enrolment_alone_no_longer_admits(app: Application) {
    app.freeze_second();
    let user = admission::member().await;
    let secret = enrol(user.id).await.expect("enrol");
    app.get("/")
        .acting_as(&user)
        .await
        .assert_redirect_to("/zone/second-factor");
    app.get("/zone/second-factor")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("zones/SecondFactor")
        .equals("admitted", false)
        .equals("enrolled", false);
    app.post("/zone/second-factor")
        .acting_as(&user)
        .form([("code", code(&secret).as_str())])
        .await
        .assert_forbidden();
    app.get("/api/org/units").acting_as(&user).await.assert_forbidden();
    app.post("/mcp").acting_as(&user).await.assert_forbidden();
    app.post("/logout").acting_as(&user).await.assert_redirect();
}

#[laravel::test]
async fn a_passed_factor_does_not_admit_without_the_key(app: Application) {
    let user = admission::member().await;
    for path in ["/", "/assigned"] {
        app.get(path)
            .acting_as(&user)
            .with_session(session_with_pass(&user))
            .await
            .assert_redirect_to("/zone/second-factor");
    }
    // No redirect loop: the factor page stays and offers only signing out.
    app.get("/zone/second-factor")
        .acting_as(&user)
        .with_session(session_with_pass(&user))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admitted", false);
    app.get("/api/org/units")
        .acting_as(&user)
        .with_session(session_with_pass(&user))
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn a_revoked_role_ends_access_at_the_next_request(app: Application) {
    let user = staff().await;
    app.get("/")
        .acting_as(&user)
        .with_session(session_with_pass(&user))
        .await
        .assert_ok();
    admission::revoke_all(&user).await;
    let revoked = app
        .get("/")
        .acting_as(&user)
        .with_session(session_with_pass(&user))
        .await;
    revoked.assert_redirect_to("/zone/second-factor");
    // The pass ended with the right: given back, the role asks for a code.
    admission::admit(&user).await;
    app.get("/")
        .acting_as(&user)
        .with_cookies_from(&revoked)
        .await
        .assert_redirect_to("/zone/second-factor");
}

#[laravel::test]
async fn the_role_of_a_unit_lead_does_not_admit(app: Application) {
    let lead = admission::lead().await;
    app.get("/")
        .acting_as(&lead)
        .with_session(session_with_pass(&lead))
        .await
        .assert_redirect_to("/zone/second-factor");
}

#[laravel::test]
async fn the_holder_is_admitted_and_the_page_says_so(app: Application) {
    let user = staff().await;
    app.get("/zone/second-factor")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admitted", true);
}

#[laravel::test]
async fn the_console_warns_when_the_person_lacks_the_key(app: Application) {
    let user = admission::member().await;
    app.command_args(["zone:second-factor", &user.email])
        .await
        .assert_successful()
        .assert_error_output_contains("zones.v3.enter");
    admission::admit(&user).await;
    app.command_args(["zone:second-factor", &user.email])
        .await
        .assert_successful()
        .assert_output_missing("zones.v3.enter")
        .assert_error_output_missing("zones.v3.enter");
}

#[laravel::test]
async fn the_first_administrator_is_admitted_by_the_bootstrap(app: Application) {
    // Without this nobody could enter a fresh zone V3 to hand out the key.
    let user = admission::member().await;
    app.command_args(["roles:bootstrap", &user.email])
        .await
        .assert_successful();
    app.get("/")
        .acting_as(&user)
        .with_session(session_with_pass(&user))
        .await
        .assert_ok();
}

// --- Read-only account on zone N's API (#159)

/// The token in `tests/fixtures/zone-n-api-token` (`app::testing`).
const N_TOKEN: &str = "testTokenOfZoneNForTheV3BuildOnly000000000000000";

#[test]
#[should_panic(expected = "zone V3 needs `ZONE_N_API_TOKEN_FILE`")]
fn zone_v3_does_not_start_without_the_token_of_zone_n() {
    let _app = app::testing::configure().with_env("ZONE_N_API_TOKEN_FILE", "").create();
}

#[test]
#[should_panic(expected = "`ZONE_N_API_TOKEN_FILE`: cannot read `/nonexistent/n_api_token`")]
fn zone_v3_does_not_start_with_an_unreadable_token_file() {
    let _app = app::testing::configure()
        .with_env("ZONE_N_API_TOKEN_FILE", "/nonexistent/n_api_token")
        .create();
}

#[laravel::test]
async fn the_client_sends_only_get_below_the_api_of_zone_n(_app: Application) {
    use laravel::http::Method;
    use laravel::http::client;

    let http = client::fake().with("localhost:8000/api/*", json!({ "units": [] }));
    let value = app::zones::n_api::get("/api/org/units", &[("q", "a b")]).await;
    assert_eq!(value.ok(), Some(json!({ "units": [] })));
    http.assert_sent(|request| {
        request.method() == Method::GET
            && request.url().starts_with("http://localhost:8000/api/org/units?q=a")
            && request.has_header("authorization", &format!("Bearer {N_TOKEN}"))
    });
    for path in ["/mcp", "/login", "/api/../logout", "/api/x?y=1"] {
        let refused = app::zones::n_api::get(path, &[]).await;
        assert_eq!(refused.map_err(|error| error.status().as_u16()), Err(500), "{path}");
    }
    http.assert_sent_count(1);
    let every: Vec<Method> = http.sent().iter().map(|request| request.method().clone()).collect();
    assert_eq!(every, [Method::GET]);
}

/// V3's server reaches N's API at its own address (#213); the browser
/// link back stays `ZONE_N_URL`.
fn with_an_internal_api_address() -> Application {
    app::testing::configure()
        .with_env("ZONE_N_API_URL", "http://172.30.231.1:8000")
        .create()
}

#[laravel::test(app = with_an_internal_api_address)]
async fn the_api_of_zone_n_is_called_at_its_own_address(app: Application) {
    use laravel::http::client;

    let http = client::fake().with("172.30.231.1:8000/api/*", json!({ "kinds": [] }));
    let value = app::zones::n_api::get("/api/org/kinds", &[]).await;
    assert_eq!(value.ok(), Some(json!({ "kinds": [] })));
    http.assert_sent(|request| {
        request.url() == "http://172.30.231.1:8000/api/org/kinds" && request.has_header("host", "localhost:8000")
    });
    http.assert_sent_count(1);
    let settings = app::zones::settings().expect("settings");
    assert_eq!(settings.n_url.as_deref(), Some("http://localhost:8000"));
    let user = staff().await;
    app.get("/")
        .acting_as(&user)
        .with_session(session_with_pass(&user))
        .await
        .assert_inertia()
        .equals("zoneLink", "http://localhost:8000");
}

#[test]
#[should_panic(
    expected = "`ZONE_N_API_URL` must be an https:// address (http:// only for localhost or a private IP address)"
)]
fn a_plain_http_api_address_on_a_public_name_stops_the_start() {
    let _app = app::testing::configure()
        .with_env("ZONE_N_API_URL", "http://n.example.test")
        .create();
}

#[laravel::test]
async fn the_console_reads_one_path_of_zone_n(app: Application) {
    use laravel::http::client;

    let http = client::fake().with("localhost:8000/api/*", json!({ "kinds": ["team"] }));
    app.command_args(["zone:n-api", "/api/org/kinds"])
        .await
        .assert_successful()
        .assert_output_contains(r#"{"kinds":["team"]}"#);
    app.command_args(["zone:n-api", "/login"])
        .await
        .assert_failed()
        .assert_error_output_contains("zone N's API:");
    http.assert_sent_count(1);
}

#[laravel::test]
async fn a_refusal_of_zone_n_is_a_bad_gateway(_app: Application) {
    use laravel::http::client;

    let _http = client::fake().with("localhost:8000/api/*", 403);
    let refused = app::zones::n_api::get("/api/org/units", &[]).await;
    assert_eq!(refused.map_err(|error| error.status().as_u16()), Err(502));
}

#[laravel::test]
async fn a_redirect_of_zone_n_is_not_followed(_app: Application) {
    use laravel::http::client;

    let http = client::fake().with(
        "localhost:8000/api/*",
        client::response()
            .status(302)
            .header("location", "http://localhost:8000/logout"),
    );
    let refused = app::zones::n_api::get("/api/org/units", &[]).await;
    assert_eq!(refused.map_err(|error| error.status().as_u16()), Err(502));
    http.assert_sent_count(1);
}

#[laravel::test]
async fn zone_v3_issues_no_reader_token(app: Application) {
    let issued = app::registry::reader::issue("zone-v3@technical.example.test", "V3").await;
    assert_eq!(issued.ok(), Some(Err(app::registry::reader::IssueRefusal::ZoneV3)));
    app.command_args(["zone:reader-token", "zone-v3@technical.example.test"])
        .await
        .assert_exit_code(1);
    app.assert_database_missing("users", json!({ "email": "zone-v3@technical.example.test" }))
        .await;
}

#[laravel::test]
async fn zone_v3_takes_no_bearer_token_itself(app: Application) {
    app.get("/api/registry")
        .header("authorization", format!("Bearer {N_TOKEN}"))
        .header("accept", "application/json")
        .with_ip(INSIDE)
        .await
        .assert_unauthorized();
}
