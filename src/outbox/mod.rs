//! Outbox of the application (#14, TKT-06, KAD-08,
//! `okf/architecture/outbox.md`): side effects are recorded in the caller's
//! transaction and delivered later by a queued job.
//!
//! * A part calls [`record`] inside its `db::transaction`; the entry exists
//!   if and only if the part's change commits.
//! * A bundle delivers its kind with an [`OutboxHandler`], registered with
//!   `inventory::submit!` in its own file; one handler per kind.
//! * The scheduler pushes [`DeliverDueOutbox`] every ten seconds; the job
//!   claims due entries with `FOR UPDATE SKIP LOCKED` (several workers never
//!   take the same entry), runs their handlers and stores the next state
//!   that `ulb_core::outbox::after_attempt` decides.
//! * Failed entries are listed for the operator (`outbox:failed`) and can be
//!   retried (`outbox:retry`); over REST and MCP as `core.outbox.failed`
//!   and `core.outbox.retry` with the key `core.outbox.manage` (#152).
//!
//! The rules (names, backoff, states) live in the framework-free core
//! (`ulb_core::outbox`).

mod classes;
mod commands;
mod console;
mod models;

use std::future::Future;
use std::pin::Pin;

use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use laravel::time::Timestamp;
use serde_json::Value;
use ulb_core::outbox::{self as rules, DedupeKey, Kind, Next, Outcome, RetryPolicy, Status};

pub use models::OutboxEntry;

/// Entries one job run delivers at most; the next run takes the rest.
pub const BATCH: i64 = 50;

/// What a handler gets for one attempt.
#[derive(Debug, Clone)]
pub struct Delivery {
    /// The entry's ID.
    pub id: u64,
    /// The dedupe key: hand it to the receiver (`Message-ID`,
    /// `Idempotency-Key`), so a repeated delivery is recognised there.
    pub key: String,
    /// The payload the part recorded.
    pub payload: Value,
    /// Number of this attempt, 1 for the first.
    pub attempt: u32,
}

/// The future a handler returns.
pub type HandlerFuture = Pin<Box<dyn Future<Output = Outcome> + Send>>;

/// The delivery of one kind of side effect, registered with
/// `inventory::submit!` by the bundle that owns the kind. The test
/// `every_registered_handler_is_valid` runs [`check`] over every handler
/// linked into the application.
#[derive(Debug)]
pub struct OutboxHandler {
    /// The kind, such as `mail.send`.
    pub kind: &'static str,
    /// Delivers one entry. It must finish within the lease
    /// (`ulb_core::outbox::LEASE_SECONDS`) and never panics on a bad
    /// payload: it answers [`Outcome::Reject`].
    pub run: fn(Delivery) -> HandlerFuture,
}

inventory::collect!(OutboxHandler);

/// The handler of `kind`, if one is registered.
#[must_use]
pub fn handler(kind: &str) -> Option<&'static OutboxHandler> {
    inventory::iter::<OutboxHandler>
        .into_iter()
        .find(|handler| handler.kind == kind)
}

/// The kinds of every registered handler, in registration order.
#[must_use]
pub fn kinds() -> Vec<&'static str> {
    inventory::iter::<OutboxHandler>
        .into_iter()
        .map(|handler| handler.kind)
        .collect()
}

/// Problems of handler `kinds` (see [`kinds`]): invalid kinds and kinds with
/// more than one handler. Empty when all is well.
#[must_use]
pub fn check(kinds: &[&str]) -> Vec<String> {
    let mut kinds = kinds.to_vec();
    let mut problems: Vec<String> = kinds
        .iter()
        .filter_map(|kind| Kind::new(kind).err())
        .map(|error| error.to_string())
        .collect();
    kinds.sort_unstable();
    let mut doubled: Vec<&str> = kinds
        .windows(2)
        .filter(|pair| pair[0] == pair[1])
        .map(|pair| pair[0])
        .collect();
    doubled.dedup();
    problems.extend(
        doubled
            .into_iter()
            .map(|kind| format!("kind `{kind}` has more than one outbox handler")),
    );
    problems
}

/// Whether [`record`] wrote a new entry or found one with the same key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// A new entry with this ID.
    New(u64),
    /// An entry with the same dedupe key exists already; nothing changed.
    Duplicate,
}

/// Records a side effect of `kind` with `payload`, identified by `key`.
/// Call it inside the `db::transaction` of the change that causes the
/// effect: a rollback removes the entry too.
///
/// # Errors
///
/// `500` for an invalid kind or key or a kind without a handler (a
/// programming error, found by the part's own tests); database errors.
pub async fn record(kind: &str, key: &str, payload: &Value) -> laravel::Result<Recorded> {
    let kind = Kind::new(kind).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let key = DedupeKey::new(key).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    if handler(kind.as_str()).is_none() {
        return Err(laravel::abort_with(
            500,
            format!("no outbox handler for kind `{}`", kind.as_str()),
        ));
    }
    let (kind, key, payload) = (kind.as_str(), key.as_str(), payload.to_string());
    let now = laravel::now().timestamp();
    let pending = Status::Pending.as_str();
    let id: Option<i64> = db::query!(
        "INSERT INTO outbox_entries (kind, dedupe_key, payload, status, attempts, available_at, created_at, updated_at)
         VALUES ({kind}, {key}, {payload}, {pending}, 0, {now}, {now}, {now})
         ON CONFLICT (dedupe_key) DO NOTHING RETURNING id"
    )
    .insert_returning_id()
    .await?;
    Ok(id.map_or(Recorded::Duplicate, |id| Recorded::New(id.unsigned_abs())))
}

/// Result of one delivery run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    /// Entries delivered.
    pub done: u32,
    /// Entries that wait for another attempt.
    pub retrying: u32,
    /// Entries that failed for good in this run.
    pub failed: u32,
}

impl Report {
    /// Whether an entry failed for good in this run, which the job logs as
    /// a warning.
    #[must_use]
    pub const fn has_failures(&self) -> bool {
        self.failed > 0
    }
}

/// Claims up to `limit` due entries and delivers them, oldest first.
///
/// # Errors
///
/// Database errors. A handler's failure is not an error here; it is stored
/// on the entry.
pub async fn deliver_due(limit: i64) -> laravel::Result<Report> {
    let mut report = Report::default();
    for entry in claim(limit).await? {
        let next = attempt(&entry).await;
        match next.status() {
            Status::Done => report.done += 1,
            Status::Pending => report.retrying += 1,
            _ => report.failed += 1,
        }
        store(entry.id, &next).await?;
    }
    Ok(report)
}

/// Marks due entries as running for one lease and counts the attempt, in
/// one statement, so two workers never claim the same entry.
async fn claim(limit: i64) -> laravel::Result<Vec<OutboxEntry>> {
    let now = laravel::now().timestamp();
    let lease_end = Timestamp::from_second(now.as_second() + rules::LEASE_SECONDS)?;
    let (pending, running) = (Status::Pending.as_str(), Status::Running.as_str());
    let mut entries = db::query!(
        "UPDATE outbox_entries SET status = {running}, attempts = attempts + 1,
             available_at = {lease_end}, updated_at = {now}
         WHERE id IN (
             SELECT id FROM outbox_entries
             WHERE status IN ({pending}, {running}) AND available_at <= {now}
             ORDER BY id LIMIT {limit} FOR UPDATE SKIP LOCKED)
         RETURNING *"
    )
    .update_returning_all_as::<OutboxEntry>()
    .await?;
    entries.sort_by_key(|entry| entry.id);
    Ok(entries)
}

/// Runs the handler of one claimed entry and decides its next state.
async fn attempt(entry: &OutboxEntry) -> Next {
    let attempt = u32::try_from(entry.attempts).unwrap_or(u32::MAX);
    let outcome = match (handler(&entry.kind), serde_json::from_str(&entry.payload)) {
        (None, _) => Outcome::Reject(format!("no outbox handler for kind `{}`", entry.kind)),
        (Some(_), Err(error)) => Outcome::Reject(format!("payload is not JSON: {error}")),
        (Some(handler), Ok(payload)) => {
            let delivery = Delivery {
                id: entry.id,
                key: entry.dedupe_key.clone(),
                payload,
                attempt,
            };
            (handler.run)(delivery).await
        }
    };
    rules::after_attempt(
        &RetryPolicy::DEFAULT,
        attempt,
        outcome,
        laravel::now().timestamp().as_second(),
    )
}

async fn store(id: u64, next: &Next) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let status = next.status().as_str();
    let id = id.cast_signed();
    match next {
        Next::Done => {
            db::query!(
                "UPDATE outbox_entries SET status = {status}, delivered_at = {now}, updated_at = {now} WHERE id = {id}"
            )
            .update()
            .await?;
        }
        Next::RetryAt { at, error } => {
            let at = Timestamp::from_second(*at)?;
            db::query!(
                "UPDATE outbox_entries SET status = {status}, available_at = {at}, last_error = {error},
                     updated_at = {now} WHERE id = {id}"
            )
            .update()
            .await?;
        }
        Next::Failed { error } => {
            db::query!(
                "UPDATE outbox_entries SET status = {status}, last_error = {error}, failed_at = {now},
                     updated_at = {now} WHERE id = {id}"
            )
            .update()
            .await?;
        }
    }
    Ok(())
}

/// Failed entries, newest first, for the operator.
///
/// # Errors
///
/// Database errors.
pub async fn failed() -> laravel::Result<Vec<OutboxEntry>> {
    let status = Status::Failed.as_str();
    db::query!("SELECT * FROM outbox_entries WHERE status = {status} ORDER BY failed_at DESC, id DESC")
        .select_as::<OutboxEntry>()
        .await
}

/// The operator's retry of a failed entry: pending again, due now, with the
/// full schedule. `Ok(Err(..))` when the entry is missing or not failed.
///
/// # Errors
///
/// Database errors.
pub async fn retry(id: u64) -> laravel::Result<Result<(), String>> {
    let Some(entry) = OutboxEntry::find(id).await? else {
        return Ok(Err(format!("no outbox entry {id}")));
    };
    let status = Status::parse(&entry.status).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    if let Err(error) = rules::check_retry(status) {
        return Ok(Err(error.to_string()));
    }
    let now = laravel::now().timestamp();
    let pending = Status::Pending.as_str();
    let id = id.cast_signed();
    db::query!(
        "UPDATE outbox_entries SET status = {pending}, attempts = 0, available_at = {now}, failed_at = NULL,
             updated_at = {now} WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(Ok(()))
}

/// The queued job that delivers due entries. It does not retry itself: the
/// entries carry their own schedule, and the next run comes in ten seconds.
#[derive(Debug, Queueable)]
pub struct DeliverDueOutbox;

#[job(name = "outbox.deliver", timeout = 4.minutes())]
impl DeliverDueOutbox {
    async fn handle(self) -> laravel::Result<()> {
        let report = deliver_due(BATCH).await?;
        if report.has_failures() {
            tracing::warn!(failed = report.failed, "outbox entries failed for good");
        }
        Ok(())
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(DeliverDueOutbox).every_ten_seconds();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_and_doubled_kinds_are_problems() {
        assert_eq!(check(&["mail.send", "gitlab.push"]), Vec::<String>::new());
        let thrice = check(&["mail.send", "mail.send", "mail.send"]);
        assert_eq!(
            thrice,
            ["kind `mail.send` has more than one outbox handler"],
            "once per kind"
        );
        let problems = check(&["mail.send", "Not A Kind", "mail.send"]);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems
                .iter()
                .any(|problem| problem == "kind `mail.send` has more than one outbox handler")
        );
    }

    #[test]
    fn a_run_has_failures_from_the_first_failed_entry_on() {
        for failed in 0..3 {
            let report = Report {
                done: 2,
                retrying: 1,
                failed,
            };
            assert_eq!(report.has_failures(), failed > 0, "{failed}");
        }
    }
}
