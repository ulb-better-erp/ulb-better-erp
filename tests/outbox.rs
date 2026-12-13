//! Outbox (#14, TKT-06, KAD-08): entries are written in the caller's
//! transaction, delivered by the job with retries and backoff, stored once
//! per dedupe key, and failed entries are visible to the operator. The pure
//! rules are tested in `crates/core/src/outbox_tests.rs`. The fixture
//! handlers `test.*` exist only in this test binary.

use std::sync::Mutex;

use app::outbox::{self, DeliverDueOutbox, Delivery, HandlerFuture, OutboxEntry, OutboxHandler, Recorded, Report};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::json;
use ulb_core::outbox::Outcome;

/// Keys and attempt numbers the fixture handlers saw.
static SEEN: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

fn seen(key: &str) -> Vec<u32> {
    SEEN.lock()
        .map(|seen| {
            seen.iter()
                .filter(|(k, _)| k == key)
                .map(|(_, attempt)| *attempt)
                .collect()
        })
        .unwrap_or_default()
}

fn remember(delivery: &Delivery) {
    if let Ok(mut seen) = SEEN.lock() {
        seen.push((delivery.key.clone(), delivery.attempt));
    }
}

fn ok(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        remember(&delivery);
        Outcome::Delivered
    })
}

/// Fails temporarily until the attempt named in the payload's `succeed_at`.
fn flaky(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        remember(&delivery);
        let succeed_at = delivery.payload["succeed_at"].as_u64().unwrap_or(u64::MAX);
        if u64::from(delivery.attempt) >= succeed_at {
            Outcome::Delivered
        } else {
            Outcome::Retry(format!("503 on attempt {}", delivery.attempt))
        }
    })
}

fn reject(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        remember(&delivery);
        Outcome::Reject("422 invalid address".to_owned())
    })
}

/// `available_at` of the entry while its handler runs, per key.
static LEASES: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());

/// Notes the lease its own entry holds during the attempt.
fn lease(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let held = entry(&delivery.key).await.map(|entry| entry.available_at.as_second());
        if let (Ok(mut leases), Some(held)) = (LEASES.lock(), held) {
            leases.push((delivery.key.clone(), held));
        }
        Outcome::Delivered
    })
}

inventory::submit! { OutboxHandler { kind: "test.ok", run: ok } }
inventory::submit! { OutboxHandler { kind: "test.lease", run: lease } }
inventory::submit! { OutboxHandler { kind: "test.flaky", run: flaky } }
inventory::submit! { OutboxHandler { kind: "test.reject", run: reject } }

async fn entry(key: &str) -> Option<OutboxEntry> {
    db::query!("SELECT * FROM outbox_entries WHERE dedupe_key = {key}")
        .select_one_as::<OutboxEntry>()
        .await
        .ok()
        .flatten()
}

async fn new_entry(kind: &str, key: &str, payload: serde_json::Value) -> u64 {
    match outbox::record(kind, key, &payload).await {
        Ok(Recorded::New(id)) => id,
        other => panic!("{other:?}"),
    }
}

#[laravel::test]
async fn every_registered_handler_is_valid(_app: Application) {
    let kinds = outbox::kinds();
    assert_eq!(outbox::check(&kinds), Vec::<String>::new());
    for kind in ["mail.send", "test.ok", "test.lease"] {
        assert!(kinds.contains(&kind), "{kind} registered: {kinds:?}");
    }
    assert!(outbox::handler("test.ok").is_some());
    assert!(outbox::handler("test.none").is_none());
}

#[laravel::test]
async fn an_entry_commits_with_the_change(_app: Application) {
    db::transaction(async |_tx| {
        outbox::record("test.ok", "commit-1", &json!({ "to": "a@example.org" })).await?;
        Ok(())
    })
    .await
    .unwrap_or_else(|error| panic!("{error}"));
    let stored = entry("commit-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!(
        (stored.kind.as_str(), stored.status.as_str(), stored.attempts),
        ("test.ok", "pending", 0)
    );
    assert_eq!(stored.payload, r#"{"to":"a@example.org"}"#);
}

#[laravel::test]
async fn a_rolled_back_change_leaves_no_entry(_app: Application) {
    let result: laravel::Result<()> = db::transaction(async |_tx| {
        outbox::record("test.ok", "rollback-1", &json!({})).await?;
        Err(laravel::abort_with(422, "the change itself failed"))
    })
    .await;
    assert!(result.is_err());
    assert!(entry("rollback-1").await.is_none());
}

#[laravel::test]
async fn the_same_key_is_stored_once(_app: Application) {
    let id = new_entry("test.ok", "dup-1", json!({ "n": 1 })).await;
    let again = outbox::record("test.ok", "dup-1", &json!({ "n": 2 })).await;
    assert_eq!(again.ok(), Some(Recorded::Duplicate));
    let stored = entry("dup-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!((stored.id, stored.payload.as_str()), (id, r#"{"n":1}"#));
}

#[laravel::test]
async fn invalid_kinds_keys_and_kinds_without_handler_are_refused(_app: Application) {
    for (kind, key) in [("Test.ok", "k-1"), ("test.ok", ""), ("test.none", "k-2")] {
        assert!(outbox::record(kind, key, &json!({})).await.is_err(), "{kind} {key:?}");
    }
    assert!(entry("k-2").await.is_none());
}

#[laravel::test]
async fn the_job_delivers_due_entries_once_with_their_key(app: Application) {
    app.freeze_second();
    app.command("outbox:failed")
        .await
        .assert_successful()
        .assert_error_output_contains("No failed outbox entries.");
    new_entry("test.ok", "deliver-1", json!({})).await;
    app.job(DeliverDueOutbox).await.assert_succeeded();
    let stored = entry("deliver-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!((stored.status.as_str(), stored.attempts), ("done", 1));
    assert_eq!(stored.delivered_at, Some(laravel::now().timestamp()));
    assert_eq!(seen("deliver-1"), [1]);
    assert_eq!(outbox::deliver_due(10).await.ok(), Some(Report::default()));
    assert_eq!(seen("deliver-1"), [1], "a done entry never runs again");
}

#[laravel::test]
async fn a_temporary_failure_is_retried_after_the_backoff(app: Application) {
    app.freeze_second();
    new_entry("test.flaky", "flaky-1", json!({ "succeed_at": 3 })).await;
    let first = outbox::deliver_due(10).await.ok();
    assert_eq!(
        first,
        Some(Report {
            done: 0,
            retrying: 1,
            failed: 0
        })
    );
    let waiting = entry("flaky-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!((waiting.status.as_str(), waiting.attempts), ("pending", 1));
    assert_eq!(waiting.last_error.as_deref(), Some("503 on attempt 1"));
    assert_eq!(
        waiting.available_at.as_second(),
        laravel::now().timestamp().as_second() + 30
    );

    app.travel(29.seconds());
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report::default()),
        "not due before the backoff"
    );
    app.travel(1.seconds());
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report {
            done: 0,
            retrying: 1,
            failed: 0
        })
    );
    let second = entry("flaky-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!(
        second.available_at.as_second(),
        laravel::now().timestamp().as_second() + 60
    );

    app.travel(60.seconds());
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report {
            done: 1,
            retrying: 0,
            failed: 0
        })
    );
    assert_eq!(seen("flaky-1"), [1, 2, 3]);
    let done = entry("flaky-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!((done.status.as_str(), done.attempts), ("done", 3));
}

#[laravel::test]
async fn after_the_last_attempt_the_operator_sees_the_failure_and_can_retry(app: Application) {
    app.freeze_second();
    let id = new_entry("test.flaky", "down-1", json!({ "succeed_at": 9 })).await;
    for _ in 0..8 {
        outbox::deliver_due(10).await.unwrap_or_else(|error| panic!("{error}"));
        app.travel(1.hours());
    }
    assert_eq!(seen("down-1"), [1, 2, 3, 4, 5, 6, 7, 8]);
    let failed = outbox::failed().await.unwrap_or_else(|error| panic!("{error}"));
    let listed = failed
        .iter()
        .find(|entry| entry.id == id)
        .unwrap_or_else(|| panic!("not listed"));
    assert_eq!((listed.status.as_str(), listed.attempts), ("failed", 8));
    assert_eq!(listed.last_error.as_deref(), Some("503 on attempt 8"));
    assert!(listed.failed_at.is_some());

    app.command("outbox:failed")
        .await
        .assert_exit_code(1)
        .assert_output_contains(&format!("{id} test.flaky down-1 after 8 attempts: 503 on attempt 8"));
    app.command(&format!("outbox:retry {id}"))
        .await
        .assert_successful()
        .assert_error_output_contains("pending again");
    let pending = entry("down-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!(
        (pending.status.as_str(), pending.attempts, pending.failed_at),
        ("pending", 0, None)
    );
    app.command(&format!("outbox:retry {id}"))
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("pending");
    outbox::deliver_due(10).await.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(seen("down-1").last(), Some(&1), "a retry starts the schedule again");
}

#[laravel::test]
async fn a_rejection_fails_at_once(app: Application) {
    app.freeze_second();
    let id = new_entry("test.reject", "reject-1", json!({})).await;
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report {
            done: 0,
            retrying: 0,
            failed: 1
        })
    );
    let stored = entry("reject-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!((stored.status.as_str(), stored.attempts), ("failed", 1));
    assert_eq!(stored.last_error.as_deref(), Some("422 invalid address"));
    app.command("outbox:run")
        .await
        .assert_exit_code(0)
        .assert_error_output_contains("0 failed");
    app.command("outbox:retry 999999999")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("no outbox entry");
    assert!(
        outbox::failed()
            .await
            .unwrap_or_default()
            .iter()
            .any(|entry| entry.id == id)
    );
}

#[laravel::test]
async fn an_entry_without_handler_or_json_fails_for_the_operator(app: Application) {
    app.freeze_second();
    let now = laravel::now().timestamp();
    for (kind, key, payload) in [("test.gone", "gone-1", "{}"), ("test.ok", "broken-1", "{not json")] {
        db::query!(
            "INSERT INTO outbox_entries (kind, dedupe_key, payload, status, attempts, available_at, created_at, updated_at)
             VALUES ({kind}, {key}, {payload}, 'pending', 0, {now}, {now}, {now})"
        )
        .insert()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    }
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report {
            done: 0,
            retrying: 0,
            failed: 2
        })
    );
    let gone = entry("gone-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert_eq!(
        gone.last_error.as_deref(),
        Some("no outbox handler for kind `test.gone`")
    );
    let broken = entry("broken-1").await.unwrap_or_else(|| panic!("entry missing"));
    assert!(
        broken
            .last_error
            .as_deref()
            .unwrap_or_default()
            .starts_with("payload is not JSON")
    );
    assert!(seen("broken-1").is_empty());
}

#[laravel::test]
async fn a_crashed_attempt_is_claimed_again_after_its_lease(app: Application) {
    app.freeze_second();
    new_entry("test.ok", "lease-1", json!({})).await;
    let key = "lease-1";
    let lease_end = laravel::now().timestamp() + 300.seconds();
    db::query!("UPDATE outbox_entries SET status = 'running', attempts = 1, available_at = {lease_end} WHERE dedupe_key = {key}")
        .update()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    app.travel(299.seconds());
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report::default()),
        "a live lease is respected"
    );
    app.travel(1.seconds());
    assert_eq!(
        outbox::deliver_due(10).await.ok(),
        Some(Report {
            done: 1,
            retrying: 0,
            failed: 0
        })
    );
    assert_eq!(seen("lease-1"), [2]);
}

#[laravel::test]
async fn a_claimed_entry_holds_its_lease_while_the_handler_runs(app: Application) {
    app.freeze_second();
    new_entry("test.lease", "lease-held", json!({})).await;
    outbox::deliver_due(10).await.unwrap_or_else(|error| panic!("{error}"));
    let held: Vec<i64> = LEASES
        .lock()
        .map(|leases| {
            leases
                .iter()
                .filter(|(key, _)| key == "lease-held")
                .map(|(_, at)| *at)
                .collect()
        })
        .unwrap_or_default();
    let lease_end = laravel::now().timestamp().as_second() + ulb_core::outbox::LEASE_SECONDS;
    assert_eq!(held, [lease_end], "no other worker takes it before the lease ends");
}

#[laravel::test]
async fn the_scheduler_delivers_the_outbox_every_ten_seconds(app: Application) {
    let listed = app.command_args(["schedule:list", "--json"]).await;
    listed.assert_successful();
    let tasks: serde_json::Value = serde_json::from_str(listed.output()).unwrap_or_else(|error| panic!("{error}"));
    let deliver = tasks
        .as_array()
        .into_iter()
        .flatten()
        .find(|task| task.to_string().contains("outbox.deliver") || task.to_string().contains("DeliverDueOutbox"))
        .unwrap_or_else(|| panic!("no outbox task in {tasks}"));
    assert_eq!(deliver["repeat_seconds"], json!(10), "{deliver}");
}

#[laravel::test]
async fn one_run_takes_at_most_its_limit_oldest_first(app: Application) {
    app.freeze_second();
    for n in 1..=3 {
        new_entry("test.ok", &format!("limit-{n}"), json!({})).await;
    }
    assert_eq!(outbox::deliver_due(2).await.ok().map(|report| report.done), Some(2));
    assert_eq!(seen("limit-1"), [1]);
    assert_eq!(seen("limit-2"), [1]);
    assert!(seen("limit-3").is_empty());
    assert_eq!(outbox::deliver_due(2).await.ok().map(|report| report.done), Some(1));
    assert_eq!(seen("limit-3"), [1]);
}

// --- The operator's view over REST and MCP (#152)

#[path = "admission/mod.rs"]
mod admission;
mod doors;

/// A member of the root with a root role holding `core.outbox.manage`.
async fn operator() -> app::models::User {
    let user = admission::member().await;
    let root = admission::root().await;
    app::roles::give_root_role("Betrieb", |entry| entry.key == "core.outbox.manage", user.id, root.id)
        .await
        .expect("role");
    user
}

fn command(name: &str) -> &'static app::registry::Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

#[laravel::test]
async fn the_operator_sees_and_retries_failed_entries_on_both_doors(_app: Application) {
    let app = &_app;
    let id = new_entry("test.reject", "op-1", json!({ "to": "person@example.test" })).await;
    assert_eq!(outbox::deliver_due(10).await.ok().map(|report| report.failed), Some(1));
    let operator = operator().await;
    let list = command("core.outbox.failed");
    for (status, body) in [
        doors::rest(app, &operator, list, &json!({})).await,
        doors::tool(app, &operator, list, &json!({})).await,
    ] {
        assert_eq!(status, 200, "{body}");
        let listed = body
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["id"] == id))
            .unwrap_or_else(|| panic!("entry {id} listed: {body}"))
            .clone();
        assert_eq!(listed["kind"], "test.reject");
        assert_eq!(listed["last_error"], "422 invalid address");
        assert_eq!(listed["attempts"], 1);
        assert!(listed.get("payload").is_none(), "the payload stays out: {listed}");
    }
    let retry = command("core.outbox.retry");
    let (status, body) = doors::rest(app, &operator, retry, &json!({ "entry_id": id })).await;
    assert_eq!((status, body), (200, json!({ "id": id, "status": "pending" })));
    assert_eq!(
        entry("op-1").await.map(|entry| entry.status),
        Some("pending".to_owned())
    );
    // Pending is not failed: a second retry is refused, alike on both doors.
    assert_eq!(
        doors::rest(app, &operator, retry, &json!({ "entry_id": id })).await.0,
        422
    );
    assert_eq!(
        doors::tool(app, &operator, retry, &json!({ "entry_id": id })).await.0,
        422
    );
    assert_eq!(
        doors::tool(app, &operator, retry, &json!({ "entry_id": 999_999_999 }))
            .await
            .0,
        404
    );
}

#[laravel::test]
async fn without_the_key_both_commands_are_refused(_app: Application) {
    let app = &_app;
    let id = new_entry("test.reject", "op-2", json!({})).await;
    assert_eq!(outbox::deliver_due(10).await.ok().map(|report| report.failed), Some(1));
    // A lead of the root holds every key that is not root-only, not this one.
    for user in [admission::member().await, admission::lead().await] {
        for (name, input) in [
            ("core.outbox.failed", json!({})),
            ("core.outbox.retry", json!({ "entry_id": id })),
        ] {
            assert_eq!(
                doors::rest(app, &user, command(name), &input).await.0,
                403,
                "{name} over REST"
            );
            assert_eq!(
                doors::tool(app, &user, command(name), &input).await.0,
                403,
                "{name} over MCP"
            );
        }
    }
    assert_eq!(entry("op-2").await.map(|entry| entry.status), Some("failed".to_owned()));
}
