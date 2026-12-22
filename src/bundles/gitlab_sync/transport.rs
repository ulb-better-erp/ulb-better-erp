//! The HTTP transport to GitLab (#18, #19): requests with the token in the header
//! `PRIVATE-TOKEN`, JSON accepted, no redirect followed (one would carry
//! the token elsewhere), a short timeout so a hanging GitLab does not hold
//! a request of the platform.

use laravel::http::client::{self, reqwest};
use laravel::time::ToSpan;
use serde_json::Value;
use ulb_bundle_gitlab_sync::api::{self, Method, Request, Response, Transport};

/// Seconds one request to GitLab may take.
pub const TIMEOUT_SECONDS: i64 = 10;

/// The message of the `400` that answers a request whose path is not plain
/// ([`api::path_is_plain`]) without sending it (#1003).
pub const NOT_PLAIN: &str = "request path is not plain";

/// Sends requests to one GitLab instance with one token.
#[derive(Clone)]
pub struct Http {
    base: String,
    token: String,
}

impl std::fmt::Debug for Http {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The token never reaches a log.
        f.debug_struct("Http").field("base", &self.base).finish_non_exhaustive()
    }
}

impl Http {
    /// A transport to the instance at `base` (checked, no trailing `/`).
    #[must_use]
    pub fn new(base: &str, token: &str) -> Self {
        Self {
            base: base.to_owned(),
            token: token.to_owned(),
        }
    }
}

impl Transport for Http {
    fn send(&self, request: &Request) -> impl Future<Output = Result<Response, String>> + Send {
        let url = request.url(&self.base);
        let token = self.token.clone();
        let (method, body) = (request.method, request.body.clone());
        // A path that does not name exactly what it spells is not sent (#1003).
        let plain = api::path_is_plain(&request.path);
        async move {
            if !plain {
                // Answered here like GitLab's `400`: a request that can never
                // be sent is not retried as if GitLab were down.
                return Ok(Response {
                    status: 400,
                    next_page: None,
                    body: serde_json::json!({ "message": NOT_PLAIN }),
                });
            }
            let pending = match method {
                Method::Get => client::get(url),
                Method::Post => client::post(url),
                Method::Put => client::put(url),
            };
            let pending = match body {
                Some(body) => pending.json(body),
                None => pending,
            };
            let response = pending
                .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
                .header("PRIVATE-TOKEN", &token)
                .header("accept", "application/json")
                .timeout(TIMEOUT_SECONDS.seconds())
                .await
                .map_err(|error| error.to_string())?;
            let status = response.status().as_u16();
            if (300..400).contains(&status) {
                return Err(format!("redirect ({status}) not followed"));
            }
            Ok(Response {
                status,
                next_page: Response::next_page_of(response.header("x-next-page")),
                body: response.json::<Value>().unwrap_or(Value::Null),
            })
        }
    }
}
