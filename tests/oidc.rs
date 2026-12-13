//! Sign-in through the organisation's identity provider (issue #8,
//! okf/architecture/identity.md).

use app::identity::account::AccountKind;
use app::models::User;
use laravel::auth::social;
use laravel::model::create;
use laravel::testing::prelude::*;

const IDP: &str = "https://idp.example.test";

fn with_idp() -> Application {
    app::testing::configure()
        .with_env("OIDC_AUTHORIZE_URL", format!("{IDP}/authorize"))
        .with_env("OIDC_TOKEN_URL", format!("{IDP}/token"))
        .with_env("OIDC_USERINFO_URL", format!("{IDP}/userinfo"))
        .with_env("OIDC_CLIENT_ID", "platform")
        .with_env("OIDC_CLIENT_SECRET", "test-secret")
        .create()
}

#[laravel::test(app = with_idp)]
async fn the_login_page_offers_the_identity_provider(app: Application) {
    app.get("/login").await.assert_inertia().equals("oidc", true);
}

#[laravel::test(app = with_idp)]
async fn the_redirect_goes_to_the_identity_provider_with_state_and_pkce(app: Application) {
    let response = app.get("/auth/oidc/redirect").await;

    response
        .assert_redirect_contains(&format!("{IDP}/authorize?"))
        .assert_redirect_contains("state=")
        .assert_redirect_contains("code_challenge=")
        .assert_redirect_contains("scope=openid");
}

#[laravel::test]
async fn without_an_identity_provider_its_routes_do_not_exist(app: Application) {
    app.get("/login").await.assert_inertia().equals("oidc", false);
    app.get("/auth/oidc/redirect").await.assert_not_found();
    app.get("/auth/oidc/callback").await.assert_not_found();
}

#[laravel::test(app = with_idp)]
async fn a_callback_without_a_started_login_is_refused(app: Application) {
    app.get("/auth/oidc/callback?code=x&state=forged")
        .await
        .assert_forbidden()
        .assert_guest();
}

#[laravel::test(app = with_idp)]
async fn the_first_sign_in_creates_a_stakeholder_without_password(app: Application) -> laravel::Result<()> {
    let _idp = social::fake().with(
        "oidc",
        social::User::fake("sub-1")
            .name("Erika Muster")
            .verified_email("Erika@Example.test"),
    );

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    let user = User::first_where(User::provider_id.eq("sub-1"))
        .await?
        .expect("account created");
    assert_eq!(user.email, "erika@example.test");
    assert_eq!(user.name, "Erika Muster");
    assert_eq!(user.account_kind(), AccountKind::Stakeholder);
    assert!(user.password.is_none());
    assert!(!user.account_kind().may_hold_gitlab_rights());

    Ok(())
}

#[laravel::test(app = with_idp)]
async fn a_returning_user_is_found_by_subject_not_by_address(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory().of_kind(AccountKind::Staff) {
        provider: laravel::auth::social::Provider::from("oidc"),
        provider_id: "sub-2",
    })
    .await?;
    // The address at the provider changed; the subject did not.
    let _idp = social::fake().with("oidc", social::User::fake("sub-2").verified_email("new@example.test"));

    app.get("/auth/oidc/callback").await.assert_authenticated_as(&user);
    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test(app = with_idp)]
async fn an_existing_account_is_never_linked_by_address(app: Application) -> laravel::Result<()> {
    let local = User::factory().create().await?;
    let _idp = social::fake().with("oidc", social::User::fake("sub-3").verified_email(&local.email));

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/login")
        .assert_session_has(
            "status",
            "Für diese E-Mail-Adresse gibt es bereits ein anderes Konto. Bitte wenden Sie sich an die Administration.",
        )
        .assert_guest();
    app.assert_database_missing("users", json!({ "provider_id": "sub-3" }))
        .await;

    Ok(())
}

#[laravel::test(app = with_idp)]
async fn a_new_account_needs_a_verified_address(app: Application) {
    let _idp = social::fake().with(
        "oidc",
        social::User::fake("sub-4").unverified_email("someone@example.test"),
    );

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();
    app.assert_database_empty("users").await;
}

#[laravel::test(app = with_idp)]
async fn a_disabled_account_of_the_provider_does_not_sign_in(app: Application) -> laravel::Result<()> {
    create!(User::factory().disabled() {
        provider: laravel::auth::social::Provider::from("oidc"),
        provider_id: "sub-5",
    })
    .await?;
    let _idp = social::fake().with("oidc", social::User::fake("sub-5").verified_email("x@example.test"));

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test(app = with_idp)]
async fn a_cancelled_sign_in_returns_to_the_login_page(app: Application) {
    let _idp = social::fake().denied("oidc");

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();
}

#[test]
#[should_panic(expected = "set all of OIDC_AUTHORIZE_URL")]
fn an_incomplete_provider_setting_stops_the_start() {
    let _app = app::testing::configure()
        .with_env("OIDC_AUTHORIZE_URL", "https://idp.example.test/a")
        .create();
}

#[test]
#[should_panic(expected = "must start with https://")]
fn a_plain_http_provider_stops_the_start() {
    let _app = app::testing::configure()
        .with_env("OIDC_AUTHORIZE_URL", "http://idp.example.test/authorize")
        .with_env("OIDC_TOKEN_URL", "https://idp.example.test/token")
        .with_env("OIDC_USERINFO_URL", "https://idp.example.test/userinfo")
        .create();
}

#[laravel::test(app = with_idp)]
async fn a_requester_known_by_mail_signs_in_with_the_organisation_login(app: Application) -> laravel::Result<()> {
    // As the mail gateway will store a requester: no password, no provider.
    let requester = create!(User {
        name: "Mail Requester",
        email: "requester@example.test",
        kind: AccountKind::Requester.as_str(),
    })
    .await?;
    let _idp = social::fake().with(
        "oidc",
        social::User::fake("sub-6").verified_email("Requester@Example.test"),
    );

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&requester);

    let user = User::find(requester.id).await?.expect("same account");
    assert_eq!(user.account_kind(), AccountKind::Stakeholder);
    assert_eq!(user.provider_id.as_deref(), Some("sub-6"));
    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test(app = with_idp)]
async fn a_requester_with_a_password_is_not_matched_by_address(app: Application) -> laravel::Result<()> {
    let requester = User::factory().of_kind(AccountKind::Requester).create().await?;
    let _idp = social::fake().with("oidc", social::User::fake("sub-7").verified_email(&requester.email));

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();
    app.assert_database_missing("users", json!({ "provider_id": "sub-7" }))
        .await;

    Ok(())
}

#[laravel::test(app = with_idp)]
async fn a_disabled_requester_known_by_mail_stays_out(app: Application) -> laravel::Result<()> {
    create!(User {
        name: "Mail Requester",
        email: "blocked@example.test",
        kind: AccountKind::Requester.as_str(),
        disabled_at: laravel::now(),
    })
    .await?;
    let _idp = social::fake().with(
        "oidc",
        social::User::fake("sub-8").verified_email("blocked@example.test"),
    );

    app.get("/auth/oidc/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

/// The `state` of the login the redirect started.
fn state_of(location: &str) -> String {
    location
        .split(['?', '&'])
        .find_map(|pair| pair.strip_prefix("state="))
        .unwrap_or_else(|| panic!("no state in {location}"))
        .to_owned()
}

#[laravel::test(app = with_idp)]
async fn the_whole_code_flow_reaches_the_token_and_user_info_endpoints(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let http = client::fake()
        .with(
            &format!("{IDP}/token"),
            serde_json::json!({ "access_token": "access-1", "token_type": "Bearer", "expires_in": 60 }),
        )
        .with(
            &format!("{IDP}/userinfo"),
            serde_json::json!({ "sub": "sub-flow", "name": "Flow Test", "email": "flow@example.test", "email_verified": true }),
        )
        .prevent_stray_requests();

    let redirect = app.get("/auth/oidc/redirect").await;
    let location = redirect.header("location").unwrap_or_default().to_owned();
    let state = state_of(&location);
    app.get(&format!("/auth/oidc/callback?code=code-1&state={state}"))
        .with_cookies_from(&redirect)
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    let user = User::first_where(User::provider_id.eq("sub-flow"))
        .await?
        .expect("account created from the user info");
    assert_eq!(
        (user.email.as_str(), user.name.as_str()),
        ("flow@example.test", "Flow Test")
    );
    http.assert_sent(|request| request.url() == format!("{IDP}/token"));
    http.assert_sent(|request| request.url() == format!("{IDP}/userinfo"));
    Ok(())
}

#[laravel::test(app = with_idp)]
async fn each_subject_of_the_provider_gets_its_own_account(app: Application) -> laravel::Result<()> {
    // Same provider, other subject; and same subject, other provider.
    let other_subject = create!(User::factory().of_kind(AccountKind::Staff) {
        provider: laravel::auth::social::Provider::from("oidc"),
        provider_id: "sub-other",
    })
    .await?;
    let other_provider = create!(User::factory().of_kind(AccountKind::Staff) {
        provider: laravel::auth::social::Provider::from("gitlab"),
        provider_id: "sub-mine",
    })
    .await?;
    let _idp = social::fake().with(
        "oidc",
        social::User::fake("sub-mine").verified_email("mine@example.test"),
    );

    app.get("/auth/oidc/callback").await.assert_authenticated();
    let mine = User::first_where(User::email.eq("mine@example.test"))
        .await?
        .expect("a new account");
    assert_ne!(mine.id, other_subject.id);
    assert_ne!(mine.id, other_provider.id);
    app.assert_database_count("users", 3).await;
    Ok(())
}
