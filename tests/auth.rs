//! Sign-in with local accounts, sessions and sign-out (issue #8,
//! okf/architecture/identity.md).

use app::identity::account::AccountKind;
use app::models::User;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

use std::sync::OnceLock;

/// The password of the test accounts, random per run so that no password
/// is written in the code (CodeQL "hard-coded cryptographic value").
fn password() -> &'static str {
    static PASSWORD: OnceLock<String> = OnceLock::new();
    PASSWORD.get_or_init(|| laravel::str::random(24))
}

/// A password that is never the accounts' password.
fn wrong() -> &'static str {
    static WRONG: OnceLock<String> = OnceLock::new();
    WRONG.get_or_init(|| format!("{}-not", password()))
}

fn without_local_accounts() -> Application {
    app::testing::configure()
        .with_env("AUTH_LOCAL_ACCOUNTS", "false")
        .create()
}

fn local_accounts() -> Application {
    app::testing::configure()
        .with_env("AUTH_LOCAL_ACCOUNTS", "true")
        .create()
}

async fn account(kind: AccountKind) -> laravel::Result<User> {
    create!(User::factory().of_kind(kind) { password: password() }).await
}

fn credentials<'a>(user: &'a User, password: &'a str) -> [(&'a str, &'a str); 2] {
    [("email", user.email.as_str()), ("password", password)]
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test(app = without_local_accounts)]
async fn the_login_page_offers_no_password_form_unless_local_accounts_are_on(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/Login")
        .equals("localAccounts", false)
        .equals("oidc", false);
}

#[laravel::test(app = without_local_accounts)]
async fn password_sign_in_is_off_unless_local_accounts_are_on(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Staff).await?;

    app.post("/login")
        .form(credentials(&user, password()))
        .await
        .assert_not_found()
        .assert_guest();

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn staff_and_stakeholders_sign_in_with_a_local_account_req_rch_03_1_5048(
    app: Application,
) -> laravel::Result<()> {
    for kind in [AccountKind::Staff, AccountKind::Stakeholder] {
        let user = account(kind).await?;

        let response = app.post("/login").form(credentials(&user, password())).await;
        response.assert_redirect_to("/").assert_authenticated_as(&user);

        app.get("/").with_cookies_from(&response).await.assert_ok();
    }

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn the_address_is_compared_without_case(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Staff).await?;
    let upper = user.email.to_uppercase();

    app.post("/login")
        .form([("email", upper.as_str()), ("password", password())])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn a_wrong_password_is_refused(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Staff).await?;

    app.post("/login")
        .from("/login")
        .form(credentials(&user, wrong()))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_session_missing_input("password")
        .assert_guest();

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn requesters_never_sign_in_even_with_a_password(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Requester).await?;

    app.post("/login")
        .from("/login")
        .form(credentials(&user, password()))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn disabled_accounts_do_not_sign_in(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory().disabled() { password: password() }).await?;

    app.post("/login")
        .from("/login")
        .form(credentials(&user, password()))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn refused_accounts_get_the_same_answer_as_a_wrong_password(app: Application) -> laravel::Result<()> {
    let disabled = create!(User::factory().disabled() { password: password() }).await?;
    let staff = account(AccountKind::Staff).await?;

    let refused = app
        .post("/login")
        .from("/login")
        .form(credentials(&disabled, password()))
        .await;
    let wrong = app
        .post("/login")
        .from("/login")
        .form(credentials(&staff, wrong()))
        .await;
    let unknown = app
        .post("/login")
        .from("/login")
        .form([("email", "nobody@example.test"), ("password", password())])
        .await;

    let message = app::http::handlers::auth::FAILED;
    for response in [refused, wrong, unknown] {
        response.assert_invalid_messages(&[("email", message)]);
    }

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn an_account_disabled_while_signed_in_is_signed_out(app: Application) -> laravel::Result<()> {
    let mut user = account(AccountKind::Staff).await?;
    let response = app.post("/login").form(credentials(&user, password())).await;
    response.assert_authenticated_as(&user);

    update!(user {
        disabled_at: laravel::now()
    })
    .await?;

    app.get("/")
        .with_cookies_from(&response)
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", app::http::handlers::auth::BLOCKED)
        .assert_guest();

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn five_failures_a_minute_lock_the_address_on_this_client(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account(AccountKind::Staff).await?;

    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form(credentials(&user, wrong()))
            .await
            .assert_redirect();
    }

    app.post("/login")
        .form(credentials(&user, password()))
        .await
        .assert_status(429)
        .assert_guest();

    app.travel(61.seconds());

    app.post("/login")
        .form(credentials(&user, password()))
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

/// Parallel wrong passwords for one address get no more tries than five
/// in a row would (#599): the limit is counted before the password is
/// looked at, not read first and counted after the failure.
#[laravel::test(app = local_accounts)]
async fn parallel_failures_get_no_more_tries_than_the_limit(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account(AccountKind::Staff).await?;

    let requests = (0..20).map(|_| {
        app.post("/login")
            .from("/login")
            .form(credentials(&user, wrong()))
            .into_future()
    });
    let answered = app::testing::at_once(requests)
        .await
        .iter()
        .filter(|response| response.status() != 429)
        .count();
    assert!(
        answered <= 5,
        "{answered} of 20 parallel wrong passwords were tried, at most 5 may be"
    );

    app.post("/login")
        .form(credentials(&user, password()))
        .await
        .assert_status(429)
        .assert_guest();

    Ok(())
}

/// Counting before the check must not turn sign-ins that succeed into
/// failures: more successes than any limit allows failures all pass.
#[laravel::test(app = local_accounts)]
async fn successes_do_not_use_up_the_limits(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account(AccountKind::Staff).await?;

    for _ in 0..55 {
        app.post("/login")
            .form(credentials(&user, password()))
            .await
            .assert_authenticated_as(&user);
    }

    Ok(())
}

/// The `429` says when the window ends: 37 seconds into a minute, 23 are
/// left (#599, `app::http::limits`).
#[laravel::test(app = local_accounts)]
async fn the_refusal_names_the_seconds_left_in_the_window(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Staff).await?;
    app.travel_to(laravel::time::Timestamp::from_second(1_700_000_017).expect("a valid time"));

    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form(credentials(&user, wrong()))
            .await;
    }
    app.post("/login")
        .form(credentials(&user, password()))
        .await
        .assert_status(429)
        .assert_header("retry-after", "23");

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn a_success_clears_only_the_counter_of_its_own_address(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let victim = account(AccountKind::Staff).await?;
    let attacker = account(AccountKind::Staff).await?;

    for _ in 0..4 {
        app.post("/login")
            .from("/login")
            .form(credentials(&victim, wrong()))
            .await;
    }
    app.post("/login")
        .form(credentials(&attacker, password()))
        .await
        .assert_authenticated_as(&attacker);

    app.post("/login")
        .from("/login")
        .form(credentials(&victim, wrong()))
        .await;
    app.post("/login")
        .form(credentials(&victim, password()))
        .await
        .assert_status(429);

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn a_session_known_before_sign_in_is_not_signed_in(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Staff).await?;

    // An attacker plants this session in the victim's browser (fixation).
    let planted = app.get("/login").await;
    app.post("/login")
        .with_cookies_from(&planted)
        .form(credentials(&user, password()))
        .await
        .assert_authenticated_as(&user);

    app.get("/")
        .with_cookies_from(&planted)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test(app = local_accounts)]
async fn sign_out_ends_the_session(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Staff).await?;
    let signed_in = app.post("/login").form(credentials(&user, password())).await;

    let signed_out = app.post("/logout").with_cookies_from(&signed_in).await;
    signed_out.assert_redirect_to("/login").assert_guest();

    app.get("/")
        .with_cookies_from(&signed_out)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn sign_out_needs_a_session(app: Application) {
    app.post("/logout").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn pages_share_only_the_safe_fields_of_the_signed_in_user(app: Application) -> laravel::Result<()> {
    let user = account(AccountKind::Stakeholder).await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .scope("auth.user", |shared| {
            shared
                .equals("id", user.id)
                .equals("name", user.name.as_str())
                .equals("email", user.email.as_str())
                .equals("kind", "stakeholder")
        });

    Ok(())
}

#[laravel::test]
async fn guests_share_no_user(app: Application) {
    app.get("/login")
        .await
        .assert_inertia()
        .equals("auth.user", serde_json::Value::Null);
}

#[laravel::test]
async fn requesters_are_stored_without_password_or_provider(app: Application) -> laravel::Result<()> {
    let requester = create!(User {
        name: "Mail Requester",
        email: "requester@example.test",
        kind: AccountKind::Requester.as_str(),
    })
    .await?;

    assert!(requester.password.is_none());
    assert!(requester.provider.is_none());
    assert_eq!(requester.account_kind(), AccountKind::Requester);
    assert!(requester.may_sign_in().is_err());
    app.assert_model_exists(&requester).await;

    Ok(())
}

#[test]
#[should_panic(expected = "AUTH_LOCAL_ACCOUNTS=true is allowed only with APP_ENV")]
fn local_accounts_in_production_stop_the_start() {
    let _app = app::testing::configure()
        .with_env("APP_ENV", "production")
        .with_env("APP_DEBUG", "false")
        .with_env("AUTH_LOCAL_ACCOUNTS", "true")
        .create();
}
