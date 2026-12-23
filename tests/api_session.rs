//! The API door in zone N (CLS-03.4, `src/registry/reader.rs`): a request
//! without a bearer token is the signed-in session's; only a request with
//! one authenticates by token.

use app::identity::account::AccountKind;
use app::models::User;
use app::registry::Method;
use laravel::model::create;
use laravel::testing::prelude::*;
use std::sync::OnceLock;

fn password() -> &'static str {
    static PASSWORD: OnceLock<String> = OnceLock::new();
    PASSWORD.get_or_init(|| laravel::str::random(24))
}

fn local_accounts() -> Application {
    app::testing::configure()
        .with_env("AUTH_LOCAL_ACCOUNTS", "true")
        .create()
}

#[laravel::test(app = local_accounts)]
async fn a_signed_in_session_reads_the_api_without_a_token(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory().of_kind(AccountKind::Staff) { password: password() }).await?;
    let login = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", password())])
        .await;
    login.assert_authenticated_as(&user);
    let path = app::registry::commands()
        .into_iter()
        .find(|command| {
            command.method == Method::Get && !command.path.contains('{') && command.path.starts_with("/api/")
        })
        .map(|command| command.path)
        .expect("a GET command without path parameters");
    let status = app
        .get(path)
        .header("accept", "application/json")
        .with_cookies_from(&login)
        .await
        .status()
        .as_u16();
    assert_ne!(status, 401, "{path}: the session counts without a bearer token");
    let status = app
        .get(path)
        .header("accept", "application/json")
        .header("authorization", "Bearer not-a-token")
        .with_cookies_from(&login)
        .await
        .status()
        .as_u16();
    assert_eq!(status, 401, "{path}: with a bearer token only the token counts");
    Ok(())
}
