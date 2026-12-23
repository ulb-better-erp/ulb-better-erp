//! Trusted proxies in zone N (#160, Z11 in okf/architecture/zones.md): the
//! client address of the sign-in limits comes from `X-Forwarded-For` only
//! when the connected peer is exactly a proxy of `TRUSTED_PROXIES`; a
//! forged header from anyone else changes nothing. Zone V3: `tests/zones_v3.rs`.
#![cfg(not(feature = "zone-v3"))]

use std::sync::OnceLock;

use app::identity::account::AccountKind;
use app::models::User;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const PROXY: [u8; 4] = [10, 9, 0, 2];
const CLIENT: [u8; 4] = [203, 0, 113, 7];

fn password() -> &'static str {
    static PASSWORD: OnceLock<String> = OnceLock::new();
    PASSWORD.get_or_init(|| format!("proxy-{}", laravel::str::random(24)))
}

fn behind_the_proxy() -> Application {
    app::testing::configure()
        .with_env("AUTH_LOCAL_ACCOUNTS", "true")
        .with_env("TRUSTED_PROXIES", "10.9.0.2")
        .create()
}

fn without_proxies() -> Application {
    app::testing::configure()
        .with_env("AUTH_LOCAL_ACCOUNTS", "true")
        .create()
}

async fn account() -> laravel::Result<User> {
    create!(User::factory().of_kind(AccountKind::Staff) { password: password() }).await
}

/// Five failed sign-ins from `peer`, the `n`-th with `forwarded(n)`.
async fn five_failures(app: &Application, user: &User, peer: [u8; 4], forwarded: impl Fn(usize) -> String) {
    for n in 0..5 {
        app.post("/login")
            .from("/login")
            .with_ip(peer)
            .header("x-forwarded-for", forwarded(n))
            .form([
                ("email", user.email.as_str()),
                ("password", &format!("{}-not", password())),
            ])
            .await
            .assert_redirect();
    }
}

async fn sign_in(app: &Application, user: &User, peer: [u8; 4], forwarded: &str) -> TestResponse {
    app.post("/login")
        .with_ip(peer)
        .header("x-forwarded-for", forwarded)
        .form([("email", user.email.as_str()), ("password", password())])
        .await
}

#[laravel::test(app = behind_the_proxy)]
async fn a_forged_header_from_a_client_does_not_escape_the_limit(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account().await?;
    five_failures(&app, &user, CLIENT, |n| format!("198.51.100.{n}")).await;
    sign_in(&app, &user, CLIENT, "198.51.100.99")
        .await
        .assert_status(429)
        .assert_guest();
    Ok(())
}

#[laravel::test(app = behind_the_proxy)]
async fn behind_the_proxy_each_client_has_its_own_counter(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account().await?;
    five_failures(&app, &user, PROXY, |_| "198.51.100.1".into()).await;
    sign_in(&app, &user, PROXY, "198.51.100.1").await.assert_status(429);
    sign_in(&app, &user, PROXY, "198.51.100.2")
        .await
        .assert_authenticated_as(&user);
    Ok(())
}

#[laravel::test(app = behind_the_proxy)]
async fn an_entry_the_client_puts_before_the_proxys_counts_for_nothing(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    // The proxy appends the address it saw; the client controls only the
    // entries before it, so the nearest untrusted entry is the client.
    let user = account().await?;
    five_failures(&app, &user, PROXY, |n| format!("192.0.2.{n}, 198.51.100.1")).await;
    sign_in(&app, &user, PROXY, "192.0.2.99, 198.51.100.1")
        .await
        .assert_status(429);
    Ok(())
}

#[laravel::test(app = without_proxies)]
async fn without_trusted_proxies_the_header_is_ignored(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account().await?;
    five_failures(&app, &user, PROXY, |n| format!("198.51.100.{n}")).await;
    sign_in(&app, &user, PROXY, "198.51.100.99").await.assert_status(429);
    Ok(())
}

#[test]
#[should_panic(expected = "`TRUSTED_PROXIES`: `*` is not one address")]
fn trusting_every_caller_stops_the_start() {
    let _app = app::testing::configure().with_env("TRUSTED_PROXIES", "*").create();
}

#[test]
#[should_panic(expected = "`TRUSTED_PROXIES`: `10.9.0.0/16` is not one address")]
fn trusting_a_network_stops_the_start() {
    let _app = app::testing::configure()
        .with_env("TRUSTED_PROXIES", "10.9.0.0/16")
        .create();
}

/// On Laravel Cloud the framework trusts every caller unless the app names
/// its proxies; the app always names them, so an empty list wins (#160).
fn on_laravel_cloud() -> Application {
    app::testing::configure()
        .with_env("AUTH_LOCAL_ACCOUNTS", "true")
        .with_env("LARAVEL_CLOUD", "1")
        .create()
}

#[laravel::test(app = on_laravel_cloud)]
async fn on_laravel_cloud_without_trusted_proxies_the_header_is_ignored(app: Application) -> laravel::Result<()> {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let user = account().await?;
    five_failures(&app, &user, PROXY, |n| format!("198.51.100.{n}")).await;
    sign_in(&app, &user, PROXY, "198.51.100.99").await.assert_status(429);
    Ok(())
}
