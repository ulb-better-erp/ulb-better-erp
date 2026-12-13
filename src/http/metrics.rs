//! Metrics in the Prometheus text format (#269), at `GET /metrics`.
//!
//! Off unless `METRICS_TOKEN` (or `METRICS_TOKEN_FILE`) is set; then only a
//! request with `Authorization: Bearer <token>` gets the metrics, every
//! other request the same `404` as an unknown page, so the endpoint tells
//! nobody it exists. Prometheus scrapes it with `bearer_token_file`.
//!
//! Request counts and durations are counted per process by the global
//! middleware [`count_requests`]; the rest is read from the database on
//! each scrape: outbox entries per kind and status (every registered kind,
//! also with zero entries), the oldest due outbox entry, queued and failed
//! jobs, and which bundles are on.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use laravel::config::Section;
use laravel::db;
use laravel::http::header;
use laravel::http::{HeaderValue, Next, Request, Response, middleware};
use laravel::prelude::*;
use laravel::time::Timestamp;
use ulb_core::outbox::Status;

use crate::registry::Views;

/// Upper bounds of the request duration histogram, in seconds.
pub const BUCKETS: [f64; 10] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0];

/// The content type Prometheus expects for the text format.
pub const CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

/// The scrape token; `None` switches the endpoint off.
#[derive(Debug, Clone, Section)]
pub struct Metrics {
    /// Shared secret of the scraper (`METRICS_TOKEN_FILE` in production).
    #[env("METRICS_TOKEN")]
    pub token: Option<String>,
}

inventory::submit! {
    Views { bundle: "core", prefix: "/metrics", routes, params: &[] }
}

fn routes(route: &mut Router) {
    route.get("/", show);
}

// Requests per status class (index 0 = 1xx ... 4 = 5xx) and the duration
// histogram; per process, so each replica reports its own.
static REQUESTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static DURATION_BUCKETS: [AtomicU64; BUCKETS.len()] = [const { AtomicU64::new(0) }; BUCKETS.len()];
static DURATION_COUNT: AtomicU64 = AtomicU64::new(0);
static DURATION_SUM_MICROS: AtomicU64 = AtomicU64::new(0);

/// Counts one answered request.
pub fn record(status: u16, took: Duration) {
    let class = usize::from(status / 100).clamp(1, 5) - 1;
    REQUESTS[class].fetch_add(1, Ordering::Relaxed);
    let seconds = took.as_secs_f64();
    for (bucket, bound) in DURATION_BUCKETS.iter().zip(BUCKETS) {
        if seconds <= bound {
            bucket.fetch_add(1, Ordering::Relaxed);
        }
    }
    DURATION_COUNT.fetch_add(1, Ordering::Relaxed);
    let micros = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
    DURATION_SUM_MICROS.fetch_add(micros, Ordering::Relaxed);
}

/// Counts every request with its status and duration. Global middleware.
#[middleware]
pub async fn count_requests(request: Request, next: Next) -> Response {
    let started = Instant::now();
    let response = next.run(request).await;
    record(response.status().as_u16(), started.elapsed());
    response
}

/// One value read from the database for a scrape.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// `(kind, status, count)` for every registered outbox kind and status.
    pub outbox: Vec<(String, &'static str, u64)>,
    /// Seconds since the oldest pending outbox entry became due; 0 if none.
    pub outbox_oldest_due_seconds: u64,
    /// Jobs waiting in the queue.
    pub queued_jobs: u64,
    /// Seconds since the oldest queued job became available; 0 if none.
    pub queue_oldest_seconds: u64,
    /// Jobs that failed for good.
    pub failed_jobs: u64,
    /// `(bundle, on)` for every registered bundle, for the instance.
    pub bundles: Vec<(&'static str, bool)>,
}

/// Whether `authorization` carries `token` as a bearer token, compared in
/// constant time. An empty configured token never matches.
#[must_use]
pub fn authorized(token: Option<&str>, authorization: Option<&str>) -> bool {
    let (Some(token), Some(given)) = (
        token.map(str::trim),
        authorization.and_then(|value| value.strip_prefix("Bearer ")),
    ) else {
        return false;
    };
    if token.is_empty() || token.len() != given.len() {
        return false;
    }
    token
        .bytes()
        .zip(given.bytes())
        .fold(0u8, |diff, (a, b)| diff | (a ^ b))
        == 0
}

/// The metrics in the text format: the database snapshot and this
/// process's request counters.
#[must_use]
pub fn render(snapshot: &Snapshot) -> String {
    let mut out = String::new();
    let mut gauge = |name: &str, help: &str, lines: &[(String, u64)]| {
        let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} gauge");
        for (labels, value) in lines {
            let _ = writeln!(out, "{name}{labels} {value}");
        }
    };
    gauge(
        "ulb_build_info",
        "Version of the running build.",
        &[(format!("{{version=\"{}\"}}", env!("CARGO_PKG_VERSION")), 1)],
    );
    let outbox: Vec<(String, u64)> = snapshot
        .outbox
        .iter()
        .map(|(kind, status, count)| (format!("{{kind=\"{}\",status=\"{status}\"}}", escape(kind)), *count))
        .collect();
    gauge("ulb_outbox_entries", "Outbox entries per kind and status.", &outbox);
    gauge(
        "ulb_outbox_oldest_due_seconds",
        "Seconds since the oldest pending outbox entry became due.",
        &[(String::new(), snapshot.outbox_oldest_due_seconds)],
    );
    gauge(
        "ulb_queue_jobs",
        "Jobs waiting in the queue.",
        &[(String::new(), snapshot.queued_jobs)],
    );
    gauge(
        "ulb_queue_oldest_seconds",
        "Seconds since the oldest queued job became available.",
        &[(String::new(), snapshot.queue_oldest_seconds)],
    );
    gauge(
        "ulb_queue_failed_jobs",
        "Jobs that failed for good.",
        &[(String::new(), snapshot.failed_jobs)],
    );
    let bundles: Vec<(String, u64)> = snapshot
        .bundles
        .iter()
        .map(|(bundle, on)| (format!("{{bundle=\"{}\"}}", escape(bundle)), u64::from(*on)))
        .collect();
    gauge(
        "ulb_bundle_on",
        "1 when the bundle is on for the instance, its dependencies included.",
        &bundles,
    );

    let _ = writeln!(
        out,
        "# HELP ulb_http_requests_total Answered requests per status class.\n# TYPE ulb_http_requests_total counter"
    );
    for (index, counter) in REQUESTS.iter().enumerate() {
        let _ = writeln!(
            out,
            "ulb_http_requests_total{{class=\"{}xx\"}} {}",
            index + 1,
            counter.load(Ordering::Relaxed)
        );
    }
    let _ = writeln!(
        out,
        "# HELP ulb_http_request_duration_seconds Time to answer a request.\n# TYPE ulb_http_request_duration_seconds histogram"
    );
    for (bucket, bound) in DURATION_BUCKETS.iter().zip(BUCKETS) {
        let _ = writeln!(
            out,
            "ulb_http_request_duration_seconds_bucket{{le=\"{bound}\"}} {}",
            bucket.load(Ordering::Relaxed)
        );
    }
    let count = DURATION_COUNT.load(Ordering::Relaxed);
    let _ = writeln!(out, "ulb_http_request_duration_seconds_bucket{{le=\"+Inf\"}} {count}");
    #[allow(clippy::cast_precision_loss)]
    let sum = DURATION_SUM_MICROS.load(Ordering::Relaxed) as f64 / 1_000_000.0;
    let _ = writeln!(out, "ulb_http_request_duration_seconds_sum {sum}");
    let _ = writeln!(out, "ulb_http_request_duration_seconds_count {count}");
    out
}

/// A label value with `\`, `"` and line breaks escaped.
fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

/// Reads the database part of a scrape.
///
/// # Errors
///
/// A database error.
pub async fn snapshot() -> laravel::Result<Snapshot> {
    let now = laravel::now().timestamp();
    let rows = db::query!("SELECT kind, status, COUNT(*) AS count FROM outbox_entries GROUP BY kind, status")
        .select()
        .await?;
    let mut stored: Vec<(String, String, u64)> = Vec::with_capacity(rows.len());
    for row in &rows {
        let count: i64 = row.try_get("count")?;
        stored.push((row.try_get("kind")?, row.try_get("status")?, count.unsigned_abs()));
    }
    let mut kinds: Vec<String> = inventory::iter::<crate::outbox::OutboxHandler>
        .into_iter()
        .map(|handler| handler.kind.to_owned())
        .chain(stored.iter().map(|(kind, _, _)| kind.clone()))
        .collect();
    kinds.sort();
    kinds.dedup();
    let mut outbox = Vec::with_capacity(kinds.len() * Status::ALL.len());
    for kind in &kinds {
        for status in Status::ALL {
            let count = stored
                .iter()
                .find(|(k, s, _)| k == kind && s == status.as_str())
                .map_or(0, |(_, _, count)| *count);
            outbox.push((kind.clone(), status.as_str(), count));
        }
    }
    let pending = Status::Pending.as_str();
    let oldest_due = db::query!(
        "SELECT MIN(available_at) AS value FROM outbox_entries WHERE status = {pending} AND available_at <= {now}"
    )
    .select()
    .await?;
    let oldest_due = first::<Option<Timestamp>>(&oldest_due)?.flatten();
    let queued = db::query!("SELECT COUNT(*) AS value FROM jobs").select().await?;
    let queued = first::<i64>(&queued)?.unwrap_or_default();
    let oldest_job = db::query!("SELECT MIN(available_at) AS value FROM jobs WHERE available_at <= {now}")
        .select()
        .await?;
    let oldest_job = first::<Option<Timestamp>>(&oldest_job)?.flatten();
    let failed = db::query!("SELECT COUNT(*) AS value FROM failed_jobs").select().await?;
    let failed = first::<i64>(&failed)?.unwrap_or_default();
    let switches = crate::registry::all_switches().await?;
    let bundles = crate::registry::bundles()
        .into_iter()
        .map(|bundle| {
            (
                bundle.key,
                ulb_core::registry::is_on(bundle.key, None, &switches, &crate::registry::depends_on),
            )
        })
        .collect();
    let age =
        |since: Option<Timestamp>| since.map_or(0, |since| (now.as_second() - since.as_second()).max(0).unsigned_abs());
    Ok(Snapshot {
        outbox,
        outbox_oldest_due_seconds: age(oldest_due),
        queued_jobs: queued.unsigned_abs(),
        queue_oldest_seconds: age(oldest_job),
        failed_jobs: failed.unsigned_abs(),
        bundles,
    })
}

/// The column `value` of the first row, `None` without a row.
fn first<T: db::Decode>(rows: &[db::AnyRow]) -> laravel::Result<Option<T>> {
    rows.first().map(|row| row.try_get::<T>("value")).transpose()
}

/// `GET /metrics`: the metrics for the scraper, `404` for everyone else.
async fn show(request: Request) -> laravel::Result<Response> {
    let token = laravel::config().section::<Metrics>().token.clone();
    let given = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    laravel::abort_unless(authorized(token.as_deref(), given), 404)?;
    let mut response = Response::new(render(&snapshot().await?));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(CONTENT_TYPE));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_configured_bearer_token_passes() {
        assert!(authorized(Some("s3cret"), Some("Bearer s3cret")));
        assert!(authorized(Some("s3cret\n"), Some("Bearer s3cret")));
        assert!(!authorized(Some("s3cret"), Some("Bearer s3creT")));
        assert!(!authorized(Some("s3cret"), Some("Bearer s3cret2")));
        assert!(!authorized(Some("s3cret"), Some("s3cret")));
        assert!(!authorized(Some("s3cret"), None));
        assert!(!authorized(None, Some("Bearer ")));
        assert!(!authorized(Some(""), Some("Bearer ")));
        assert!(!authorized(Some("  "), Some("Bearer ")));
    }

    #[test]
    fn a_token_passes_exactly_when_every_byte_matches() {
        // Every pair of two-byte tokens: differences in two bytes must not
        // cancel each other out.
        let alphabet = ["a", "b", "c", "d"];
        let tokens: Vec<String> = alphabet
            .iter()
            .flat_map(|first| alphabet.iter().map(move |second| format!("{first}{second}")))
            .collect();
        for token in &tokens {
            for given in &tokens {
                let header = format!("Bearer {given}");
                assert_eq!(
                    authorized(Some(token), Some(&header)),
                    token == given,
                    "{token} / {given}"
                );
            }
        }
    }

    #[test]
    fn the_duration_sum_is_in_seconds() {
        record(200, Duration::from_secs(3));
        let before = DURATION_SUM_MICROS.load(Ordering::Relaxed);
        let text = render(&Snapshot::default());
        let after = DURATION_SUM_MICROS.load(Ordering::Relaxed);
        let sum: f64 = text
            .lines()
            .find_map(|line| line.strip_prefix("ulb_http_request_duration_seconds_sum "))
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| panic!("no sum in {text}"));
        #[allow(clippy::cast_precision_loss)]
        let (low, high) = (before as f64 / 1e6, after as f64 / 1e6);
        assert!(sum >= 3.0 && (low..=high).contains(&sum), "{low} <= {sum} <= {high}");
    }

    #[test]
    fn a_request_lands_in_its_class_and_every_bucket_from_its_duration_up() {
        let before: Vec<u64> = DURATION_BUCKETS.iter().map(|b| b.load(Ordering::Relaxed)).collect();
        let class_before = REQUESTS[4].load(Ordering::Relaxed);
        record(503, Duration::from_millis(30));
        assert_eq!(REQUESTS[4].load(Ordering::Relaxed), class_before + 1);
        for ((bucket, bound), before) in DURATION_BUCKETS.iter().zip(BUCKETS).zip(before) {
            let added = bucket.load(Ordering::Relaxed) - before;
            assert!(added >= u64::from(bound >= 0.03), "bucket {bound}");
        }
        // Odd statuses stay in range.
        record(0, Duration::ZERO);
        record(999, Duration::ZERO);
    }

    #[test]
    fn the_text_format_has_help_type_and_escaped_labels() {
        let text = render(&Snapshot {
            outbox: vec![("mail.\"send\"".into(), "failed", 2)],
            outbox_oldest_due_seconds: 7,
            queued_jobs: 3,
            queue_oldest_seconds: 4,
            failed_jobs: 1,
            bundles: vec![("chat", true), ("files", false)],
        });
        assert!(
            text.contains("ulb_outbox_entries{kind=\"mail.\\\"send\\\"\",status=\"failed\"} 2"),
            "{text}"
        );
        assert!(text.contains("ulb_bundle_on{bundle=\"files\"} 0"));
        assert!(text.contains("ulb_queue_failed_jobs 1"));
        assert!(text.contains("ulb_http_request_duration_seconds_bucket{le=\"+Inf\"}"));
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let name = line.split(['{', ' ']).next().unwrap_or_default();
            let family = name
                .trim_end_matches("_bucket")
                .trim_end_matches("_sum")
                .trim_end_matches("_count");
            assert!(text.contains(&format!("# TYPE {family} ")), "no TYPE for {name}");
        }
    }
}
