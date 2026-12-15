//! Settings of the organisation's identity provider (I9 in
//! okf/architecture/identity.md).

/// Endpoints of the organisation's identity provider (`OpenID` Connect).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcEndpoints {
    /// Authorization endpoint.
    pub authorize: String,
    /// Token endpoint.
    pub token: String,
    /// User info endpoint.
    pub userinfo: String,
}

/// Why the `OpenID` Connect settings cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OidcConfigError {
    /// Only some of the three endpoints are set.
    #[error("set all of OIDC_AUTHORIZE_URL, OIDC_TOKEN_URL and OIDC_USERINFO_URL, or none")]
    Incomplete,
    /// An endpoint is not `https://`, and not on the local machine (nor,
    /// in a demo, a Compose service).
    #[error("`{0}` must start with https:// (http:// only for localhost, and in a demo for a Compose service)")]
    Insecure(String),
}

/// Checks the endpoint settings: all three or none; `https://`, except
/// `http://` on the local machine for tests and development, and with
/// `service_http` (demo environments, okf/ops/keycloak-demo.md) `http://`
/// to a host name without a dot: a Compose service such as `keycloak`,
/// reached inside the Compose network only.
///
/// # Errors
///
/// Returns the first problem found.
pub fn oidc_endpoints(
    authorize: Option<&str>,
    token: Option<&str>,
    userinfo: Option<&str>,
    service_http: bool,
) -> Result<Option<OidcEndpoints>, OidcConfigError> {
    match (set(authorize), set(token), set(userinfo)) {
        (None, None, None) => Ok(None),
        (Some(authorize), Some(token), Some(userinfo)) => {
            for url in [authorize, token, userinfo] {
                if !is_secure_url(url, service_http) {
                    return Err(OidcConfigError::Insecure(url.to_owned()));
                }
            }
            Ok(Some(OidcEndpoints {
                authorize: authorize.to_owned(),
                token: token.to_owned(),
                userinfo: userinfo.to_owned(),
            }))
        }
        _ => Err(OidcConfigError::Incomplete),
    }
}

fn set(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn is_secure_url(url: &str, service_http: bool) -> bool {
    if url.starts_with("https://") {
        return url.len() > "https://".len();
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = if host.starts_with('[') {
        host.split_once(']').map_or(host, |(host, _)| &host[1..])
    } else {
        host.split(':').next().unwrap_or_default()
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1") || service_http && !host.is_empty() && !host.contains(['.', ':'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oidc_is_off_without_endpoints() {
        assert_eq!(oidc_endpoints(None, None, None, false), Ok(None));
        assert_eq!(oidc_endpoints(Some(" "), Some(""), None, false), Ok(None));
    }

    #[test]
    fn oidc_needs_all_three_endpoints() {
        let url = Some("https://idp.example.test/a");
        assert_eq!(oidc_endpoints(url, None, None, false), Err(OidcConfigError::Incomplete));
        assert_eq!(oidc_endpoints(None, url, url, false), Err(OidcConfigError::Incomplete));
        assert_eq!(oidc_endpoints(url, url, None, false), Err(OidcConfigError::Incomplete));
    }

    #[test]
    fn oidc_endpoints_are_kept_trimmed() {
        let endpoints = oidc_endpoints(
            Some(" https://idp.example.test/auth "),
            Some("https://idp.example.test/token"),
            Some("https://idp.example.test/userinfo"),
            false,
        );
        assert_eq!(
            endpoints,
            Ok(Some(OidcEndpoints {
                authorize: "https://idp.example.test/auth".into(),
                token: "https://idp.example.test/token".into(),
                userinfo: "https://idp.example.test/userinfo".into(),
            }))
        );
    }

    #[test]
    fn a_demo_may_reach_a_compose_service_over_http_and_nothing_else() {
        let ok = "https://idp.example.test/x";
        for service in ["http://keycloak:8080/idp/realms/ulb-demo/token", "http://keycloak/x"] {
            assert!(
                oidc_endpoints(Some(ok), Some(service), Some(ok), true).is_ok(),
                "{service}"
            );
            assert_eq!(
                oidc_endpoints(Some(ok), Some(service), Some(ok), false),
                Err(OidcConfigError::Insecure(service.to_owned())),
                "{service}"
            );
        }
        for bad in [
            "http://idp.example.test/x",
            "http://10.0.0.5:8080/x",
            "http://[fe80::1]/x",
            "http://keycloak@evil.example.test/x",
            "http:///x",
            "ftp://keycloak/x",
        ] {
            assert_eq!(
                oidc_endpoints(Some(ok), Some(bad), Some(ok), true),
                Err(OidcConfigError::Insecure(bad.to_owned())),
                "{bad}"
            );
        }
    }

    #[test]
    fn oidc_endpoints_must_be_https_except_on_the_local_machine() {
        let ok = "https://idp.example.test/x";
        for local in [
            "http://localhost:8080/auth",
            "http://127.0.0.1/auth",
            "http://[::1]:9000/auth",
            "http://localhost",
        ] {
            assert!(
                oidc_endpoints(Some(local), Some(ok), Some(ok), false).is_ok(),
                "{local}"
            );
        }
        for bad in [
            "http://idp.example.test/auth",
            "http://localhost.example.test/auth",
            "http://localhost@evil.example.test/auth",
            "http://127.0.0.1.evil.example.test/",
            "ftp://localhost/auth",
            "https://",
            "javascript:alert(1)",
        ] {
            assert_eq!(
                oidc_endpoints(Some(ok), Some(bad), Some(ok), false),
                Err(OidcConfigError::Insecure(bad.to_owned())),
                "{bad}"
            );
        }
    }
}
