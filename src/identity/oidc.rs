use crate::identity::account::{AccountKind, normalize_email};
use laravel::auth::social::{self, Driver, Profile, Provider, Tokens};
use laravel::model::{create, update};

use super::OidcEndpoints;

use crate::models::User;

/// The name of the identity provider in routes and in `users.provider`.
pub const OIDC: &str = "oidc";

/// Driver for the organisation's `OpenID` Connect provider. Laravel's social
/// login handles state, PKCE and the code exchange; this driver names the
/// endpoints and reads the profile from the user info endpoint.
#[derive(Debug, Clone)]
pub struct Oidc {
    endpoints: Option<OidcEndpoints>,
}

impl Oidc {
    /// A driver for the given endpoints; without endpoints every login
    /// fails, and the routes answer `404` before they reach the driver.
    pub const fn new(endpoints: Option<OidcEndpoints>) -> Self {
        Self { endpoints }
    }

    fn endpoint(&self, pick: fn(&OidcEndpoints) -> &String) -> String {
        self.endpoints.as_ref().map(pick).cloned().unwrap_or_default()
    }
}

impl Driver for Oidc {
    fn authorize_url(&self) -> String {
        self.endpoint(|endpoints| &endpoints.authorize)
    }

    fn token_url(&self) -> String {
        self.endpoint(|endpoints| &endpoints.token)
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        let Some(endpoints) = &self.endpoints else {
            return Err(social::Error::Provider(
                "the identity provider is not configured".to_owned(),
            ));
        };
        tokens.user_info(endpoints.userinfo.clone()).await
    }
}

/// Why a profile of the identity provider gets no account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAccount {
    /// The provider sent no verified email address for a new account.
    NoVerifiedEmail,
    /// Another account already uses the address. Accounts are never linked
    /// by email address, except requesters known only by mail
    /// (okf/architecture/identity.md, I4).
    EmailTaken,
}

/// Finds the account of a profile by the provider's stable subject, or
/// creates one of the kind [`AccountKind::FIRST_SIGN_IN`].
///
/// # Errors
///
/// Fails when the database fails.
pub async fn account_for(profile: &social::User) -> laravel::Result<Result<User, NoAccount>> {
    let provider = Provider::from(OIDC);
    let linked = User::first_where(User::provider.eq(&provider) & User::provider_id.eq(&profile.id)).await?;
    if let Some(user) = linked {
        return Ok(Ok(user));
    }

    let Some(email) = profile.verified_email().map(normalize_email) else {
        return Ok(Err(NoAccount::NoVerifiedEmail));
    };
    if let Some(mut existing) = User::first_where(User::email.eq(&email)).await? {
        if !is_mail_requester(&existing) {
            return Ok(Err(NoAccount::EmailTaken));
        }
        // A requester known only by mail signs in with the organisation's
        // login for the first time (TKT-11): the account is taken over by
        // the provider's verified address and gets the first sign-in kind.
        update!(existing {
            kind: AccountKind::FIRST_SIGN_IN.as_str(),
            provider: &provider,
            provider_id: &profile.id,
            email_verified_at: laravel::now(),
        })
        .await?;
        return Ok(Ok(existing));
    }

    let user = create!(User {
        name: profile.name.as_deref().unwrap_or(&email),
        email: &email,
        email_verified_at: laravel::now(),
        kind: AccountKind::FIRST_SIGN_IN.as_str(),
        provider: &provider,
        provider_id: &profile.id,
    })
    .await?;

    Ok(Ok(user))
}

/// A requester created from a mail: no password, no provider. Only such an
/// account is ever matched by address (I4 in okf/architecture/identity.md).
fn is_mail_requester(user: &User) -> bool {
    user.account_kind() == AccountKind::Requester && user.password.is_none() && user.provider.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_driver_names_the_configured_endpoints() {
        let endpoints = OidcEndpoints {
            authorize: "https://idp.test/authorize".to_owned(),
            token: "https://idp.test/token".to_owned(),
            userinfo: "https://idp.test/userinfo".to_owned(),
        };
        let driver = Oidc::new(Some(endpoints));
        assert_eq!(driver.authorize_url(), "https://idp.test/authorize");
        assert_eq!(driver.token_url(), "https://idp.test/token");
        assert_eq!(Oidc::new(None).token_url(), "");
    }
}
