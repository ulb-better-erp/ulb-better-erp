//! A claim never takes more rows than its limit, whatever plan Postgres
//! picks. `UPDATE … WHERE id IN (SELECT … LIMIT n FOR UPDATE SKIP LOCKED)`
//! claimed three outbox entries for a limit of two when the planner chose a
//! nested-loop semi join: it runs the locking subquery again for every
//! outer row, the rows this statement already updated are skipped by the
//! lock, and the LIMIT reaches past them. Which plan Postgres picks depends
//! on the table statistics, so the outbox test failed only now and then.
//! Picking the rows in a `MATERIALIZED` CTE runs the subquery exactly once.

use std::path::Path;
use std::sync::Mutex;

use app::outbox::{self, Connection, Delivery, HandlerFuture, OutboxHandler, Recorded};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::json;
use ulb_core::outbox::Outcome;

static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn ok(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        if let Ok(mut seen) = SEEN.lock() {
            seen.push(delivery.key.clone());
        }
        Outcome::Delivered
    })
}

inventory::submit! { OutboxHandler { kind: "claim.ok", run: ok, connection: Connection::Internal } }

fn seen(prefix: &str) -> Vec<String> {
    SEEN.lock()
        .map(|seen| seen.iter().filter(|key| key.starts_with(prefix)).cloned().collect())
        .unwrap_or_default()
}

/// Turns off the given planner settings for the rest of the test's
/// transaction, so the claim runs with a plan Postgres may pick on other
/// table statistics.
async fn plan_with(disabled: &[&str]) {
    for &setting in disabled {
        db::query!("SELECT set_config({setting}, 'off', true)")
            .statement()
            .await
            .unwrap_or_else(|error| panic!("{error}"));
    }
}

/// Five due entries, delivered two at a time: each run takes at most its
/// limit, the oldest first, and every entry exactly once.
async fn claims_at_most_its_limit(app: &Application, disabled: &[&str]) {
    app.freeze_second();
    plan_with(disabled).await;
    let prefix = format!("plan-{}-", disabled.join("-"));
    let keys: Vec<String> = (1..=5).map(|n| format!("{prefix}{n}")).collect();
    for key in &keys {
        assert!(matches!(
            outbox::record("claim.ok", key, &json!({})).await,
            Ok(Recorded::New(_))
        ));
    }
    for expected in [2, 2, 1, 0] {
        let done = outbox::deliver_due(2).await.ok().map(|report| report.done);
        assert_eq!(done, Some(expected), "{disabled:?}");
    }
    assert_eq!(seen(&prefix), keys, "{disabled:?}: oldest first, each once");
}

#[laravel::test]
async fn a_run_claims_at_most_its_limit_with_the_default_plan(app: Application) {
    claims_at_most_its_limit(&app, &[]).await;
}

#[laravel::test]
async fn a_run_claims_at_most_its_limit_without_index_scans(app: Application) {
    claims_at_most_its_limit(&app, &["enable_indexscan", "enable_bitmapscan"]).await;
}

/// The plan that claimed three entries for a limit of two: a nested-loop
/// semi join runs the locking subquery again for every outer row.
#[laravel::test]
async fn a_run_claims_at_most_its_limit_with_a_nested_loop_semi_join(app: Application) {
    let disabled = [
        "enable_hashjoin",
        "enable_mergejoin",
        "enable_material",
        "enable_sort",
        "enable_hashagg",
    ];
    claims_at_most_its_limit(&app, &disabled).await;
}

/// Every Rust source of the workspace that the application builds from.
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, found: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                found.push((path.display().to_string(), text));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    walk(&root.join("src"), &mut found);
    walk(&root.join("crates"), &mut found);
    found
}

/// The text before the parenthesis that opens the group `at` sits in, or
/// `None` when `at` is not inside any parenthesis.
fn opener_before(text: &str, at: usize) -> Option<&str> {
    let mut depth = 0_usize;
    for (index, char) in text[..at].char_indices().rev() {
        match char {
            ')' => depth += 1,
            '(' if depth == 0 => return Some(text[..index].trim_end()),
            '(' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where a locking clause sits in a query: in the statement itself (the
/// group a macro call opens) or in a materialized CTE is safe; anywhere else
/// it is a subquery that Postgres may run more than once.
fn locks_in_a_subquery(text: &str, at: usize) -> bool {
    match opener_before(text, at) {
        None => false,
        Some(before) => !(before.ends_with('!') || before.ends_with("MATERIALIZED")),
    }
}

#[test]
fn the_scan_tells_a_locking_subquery_from_a_safe_one() {
    let cases = [
        ("db::query!(\"SELECT id FROM t ORDER BY id LIMIT 1 FOR UPDATE\")", false),
        (
            "db::query!(\"WITH p AS MATERIALIZED (SELECT id FROM t LIMIT 2 FOR UPDATE SKIP LOCKED) UPDATE t\")",
            false,
        ),
        (
            "db::query!(\"UPDATE t SET a = 1 WHERE id IN (SELECT id FROM t LIMIT 2 FOR UPDATE SKIP LOCKED)\")",
            true,
        ),
        (
            "db::query!(\"WITH p AS (SELECT id FROM t WHERE f(id) LIMIT 2 FOR UPDATE) UPDATE t\")",
            true,
        ),
        (
            "db::query!(\"UPDATE t SET a = 1 WHERE id = ANY(ARRAY(SELECT id FROM t LIMIT 2 FOR UPDATE))\")",
            true,
        ),
    ];
    for (text, expected) in cases {
        let at = text.find("FOR UPDATE").unwrap_or_default();
        assert_eq!(locks_in_a_subquery(text, at), expected, "{text}");
    }
}

/// The whole class: no query locks rows in a subquery that is not a
/// materialized CTE, so no plan can run the locking part twice.
#[test]
fn every_locking_subquery_is_a_materialized_cte() {
    let mut problems = Vec::new();
    for (path, text) in sources() {
        for (at, _) in text.match_indices("FOR UPDATE") {
            if locks_in_a_subquery(&text, at) {
                problems.push(path.clone());
            }
        }
    }
    assert!(
        problems.is_empty(),
        "lock rows in `WITH … AS MATERIALIZED (…)`, not in a subquery: {problems:?}"
    );
}
