use crate::identity::{self, OidcConfigError, OidcEndpoints};
use laravel::config::Section;

/// Sign-in settings (okf/architecture/identity.md). The client ID and
/// secret of the identity provider are read by Laravel's social login from
/// `OIDC_CLIENT_ID` and `OIDC_CLIENT_SECRET` (or `OIDC_CLIENT_SECRET_FILE`).
#[derive(Debug, Clone, Section)]
pub struct Identity {
    /// Sign-in with a local account and password; for test and demo
    /// environments only, off unless set.
    #[env("AUTH_LOCAL_ACCOUNTS", default = false)]
    pub local_accounts: bool,
    #[env("OIDC_AUTHORIZE_URL")]
    pub oidc_authorize_url: Option<String>,
    #[env("OIDC_TOKEN_URL")]
    pub oidc_token_url: Option<String>,
    #[env("OIDC_USERINFO_URL")]
    pub oidc_userinfo_url: Option<String>,
    #[env("OIDC_CLIENT_ID")]
    pub oidc_client_id: Option<String>,
    /// `APP_ENV` again: a demo may reach its provider as a Compose service
    /// over `http://` (okf/ops/keycloak-demo.md); unset counts as production.
    #[env("APP_ENV", default = "production")]
    pub app_env: String,
}

impl Identity {
    /// The identity provider's endpoints, `None` when it is not configured.
    ///
    /// # Errors
    ///
    /// Fails when only some endpoints are set or one is not `https://`.
    pub fn oidc_endpoints(&self) -> Result<Option<OidcEndpoints>, OidcConfigError> {
        identity::oidc_endpoints(
            self.oidc_authorize_url.as_deref(),
            self.oidc_token_url.as_deref(),
            self.oidc_userinfo_url.as_deref(),
            identity::environments::LOCAL_ACCOUNT_ENVIRONMENTS.contains(&self.app_env.as_str()),
        )
    }

    /// Whether the login page offers the identity provider.
    pub fn oidc_enabled(&self) -> bool {
        let has_client = self.oidc_client_id.as_deref().is_some_and(|id| !id.trim().is_empty());
        has_client && matches!(self.oidc_endpoints(), Ok(Some(_)))
    }
}
