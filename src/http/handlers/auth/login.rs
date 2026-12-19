use laravel::auth::Auth;
use laravel::config::Section;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use super::FAILED;
use crate::config::identity::Identity;
use crate::http::handlers::home;
use crate::http::limits;
use crate::identity;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
}

/// The login page: the identity provider and, in test and demo
/// environments, the form for local accounts.
#[laravel::auth::page(login)]
pub async fn show(identity: Section<Identity>) -> Page {
    inertia::render(
        "auth/Login",
        props! {
            localAccounts => identity.local_accounts,
            oidc => identity.oidc_enabled(),
        },
    )
}

/// Signs in a local account. Failures count against three limits
/// (`crate::identity::sign_in_throttles`); a refused account gets the
/// same answer as a wrong password.
pub async fn store(
    auth: Auth<User>,
    identity: Section<Identity>,
    login: ValidRequest<Login>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(identity.local_accounts, 404)?;

    let throttles = identity::sign_in_throttles(&login.email, &login.request().ip().to_string());
    // Counted before the password is looked at, so parallel guesses cannot
    // all pass together; a failure keeps its count.
    let limits: Vec<_> = throttles
        .iter()
        .map(|throttle| (throttle.key.clone(), throttle.limit()))
        .collect();
    let reservation = limits::reserve(&limits).await?;

    let user = auth.validate(&login.email, &login.password).await?;
    let Some(user) = user.filter(|user| user.may_sign_in().is_ok()) else {
        invalid!(email => FAILED);
    };

    // Only the pair's counter is cleared: a valid account must not reset the
    // counters of its IP or of other addresses, nor use them up.
    limits::clear(&limits[0].0, limits[0].1).await?;
    reservation.give_back_except(&limits[0].0).await?;
    auth.login(&user).await?;

    Ok(Redirect::intended(home::show, ()))
}
