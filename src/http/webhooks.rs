//! Webhooks of other systems (#20): `POST /webhooks/<name>`, answered by
//! the bundle that registered the name. One global middleware serves them
//! all, like the CSP reports: before sessions, the request token and the
//! second factor, none of which another system's request carries; and no
//! bundle edits `src/app.rs` or a route file for its webhook.
//!
//! * A bundle registers [`Webhook`] with `inventory::submit!` in its own
//!   file; it checks the caller itself (a shared secret, compared in
//!   constant time) and answers `404` to a wrong one, so the endpoint tells
//!   nobody it exists.
//! * Here: the bundle must be on for the instance (`404` otherwise), each
//!   address gets [`PER_MINUTE`] calls a minute (`429`), the body is at
//!   most [`MAX_BODY`] bytes (`413`) and JSON (`400`).
//! * A call whose connection is not cleared for its data is not taken
//!   (`404`; `okf/architecture/data-access.md`, #369).
//! * `every_webhook_has_its_own_path_under_webhooks` checks the paths.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use laravel::axum::body::to_bytes;
use laravel::http::{IntoResponse, Method, Next, Request, Response, StatusCode, middleware};
use laravel::rate_limit::{self, Limit};
use serde_json::Value;

/// Prefix of every webhook path.
pub const PREFIX: &str = "/webhooks/";

/// Largest body read; GitLab's merge request events with long
/// descriptions stay well below.
pub const MAX_BODY: usize = 1024 * 1024;

/// Calls per address and minute; a busy GitLab sends a few per second.
pub const PER_MINUTE: u32 = 600;

/// One call: the headers (names in lower case) and the JSON body.
#[derive(Debug, Clone)]
pub struct Inbound {
    /// Header names in lower case; a repeated header keeps its last value.
    pub headers: BTreeMap<String, String>,
    /// The body as JSON.
    pub body: Value,
}

impl Inbound {
    /// The value of header `name` (lower case), if sent.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// What a webhook's handler returns.
pub type WebhookFuture = Pin<Box<dyn Future<Output = laravel::Result<StatusCode>> + Send>>;

/// A webhook of a bundle.
#[derive(Debug)]
pub struct Webhook {
    /// The bundle; its instance switch decides.
    pub bundle: &'static str,
    /// The full path, starting with [`PREFIX`], such as `/webhooks/gitlab`.
    pub path: &'static str,
    /// Answers one call.
    pub handle: fn(Inbound) -> WebhookFuture,
    /// The system that calls and the class of the data it brings (DAC-01,
    /// #369): a call is not taken while the connection is not cleared for
    /// it (`404`, as for a switched-off bundle).
    pub connection: crate::outbox::Connection,
}

inventory::collect!(Webhook);

/// Every registered webhook.
#[must_use]
pub fn webhooks() -> Vec<&'static Webhook> {
    inventory::iter::<Webhook>.into_iter().collect()
}

/// Problems of the registered webhooks: a path outside [`PREFIX`] or used
/// twice. Empty when all is well.
#[must_use]
pub fn problems() -> Vec<String> {
    problems_of(webhooks().into_iter().map(|hook| hook.path))
}

fn problems_of<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for path in paths {
        let name = path.strip_prefix(PREFIX).unwrap_or_default();
        if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'-') {
            problems.push(format!("webhook path `{path}` is not {PREFIX}<lower-case name>"));
        }
        if seen.contains(&path) {
            problems.push(format!("webhook path `{path}` is registered twice"));
        }
        seen.push(path);
    }
    problems
}

async fn answer(hook: &Webhook, request: Request) -> laravel::Result<StatusCode> {
    let switches = crate::registry::all_switches().await?;
    if !ulb_core::registry::is_on(hook.bundle, None, &switches, &crate::registry::depends_on) {
        return Ok(StatusCode::NOT_FOUND);
    }
    if let Some(reason) = crate::outbox::connections::held(hook.connection).await {
        tracing::warn!(path = hook.path, %reason, "webhook held");
        return Ok(StatusCode::NOT_FOUND);
    }
    let key = format!("webhooks:{}:{}", hook.path, request.ip());
    rate_limit::attempt(&key, Limit::per_minute(PER_MINUTE)).await??;
    let http = request.into_http();
    let headers = http
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.as_str().to_lowercase(), value.to_str().ok()?.to_owned())))
        .collect();
    let Ok(bytes) = to_bytes(http.into_body(), MAX_BODY).await else {
        return Ok(StatusCode::PAYLOAD_TOO_LARGE);
    };
    let Ok(body) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(StatusCode::BAD_REQUEST);
    };
    (hook.handle)(Inbound { headers, body }).await
}

/// Answers `POST` on a registered webhook path; every other request goes on.
#[middleware]
pub async fn webhooks_middleware(request: Request, next: Next) -> laravel::Result<Response> {
    if request.method() == Method::POST && request.path().starts_with(PREFIX) {
        let path = request.path().to_owned();
        if let Some(hook) = webhooks().into_iter().find(|hook| hook.path == path) {
            return Ok(answer(hook, request).await?.into_response());
        }
    }
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_must_be_a_lower_case_name_under_the_prefix_and_used_once() {
        assert_eq!(
            problems_of(["/webhooks/gitlab", "/webhooks/mail-in"]),
            Vec::<String>::new()
        );
        for bad in [
            "/webhooks/",
            "/hooks/gitlab",
            "/webhooks/GitLab",
            "/webhooks/a/b",
            "/webhooks/a_b",
        ] {
            assert_eq!(problems_of([bad]).len(), 1, "{bad}");
        }
        assert_eq!(
            problems_of(["/webhooks/gitlab", "/webhooks/gitlab"]),
            vec!["webhook path `/webhooks/gitlab` is registered twice".to_owned()]
        );
    }
}
