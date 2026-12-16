use serde_json::json;

use super::*;
use crate::recorded::{Recorded, block_on};

const AFTER: &str = "2026-09-01T00:00:00Z";

fn at(stamp: &str) -> i64 {
    millis(stamp).expect("time stamp")
}

#[test]
fn requests_ask_gitlab_for_successful_production_deployments_and_incidents() {
    assert_eq!(
        deployments(101, "production", AFTER).page(1).key(),
        "GET /api/v4/projects/101/deployments?environment=production&status=success&order_by=finished_at&sort=asc\
         &finished_after=2026-09-01T00%3A00%3A00Z&per_page=100&page=1"
    );
    assert_eq!(
        shipped(101, 901).key(),
        "GET /api/v4/projects/101/deployments/901/merge_requests"
    );
    assert_eq!(
        incidents(101, AFTER).key(),
        "GET /api/v4/projects/101/issues?issue_type=incident&scope=all&updated_after=2026-09-01T00%3A00%3A00Z"
    );
}

#[test]
fn production_is_the_tier_or_without_a_tier_the_name() {
    assert!(is_production(Some("production"), "live"));
    assert!(!is_production(Some("staging"), "production"));
    assert!(is_production(None, "production"));
    assert!(!is_production(None, "review/x"));
}

fn portal() -> (Recorded, ProjectRead) {
    let gitlab = Recorded::cassette();
    let read = block_on(read_project(&gitlab, 101, AFTER, AFTER)).expect("read");
    (gitlab, read)
}

// req: KPI-01.1
#[test]
fn a_project_reads_its_production_deployments_and_what_they_shipped() {
    let (gitlab, read) = portal();
    // 904 has no readable time and is left out; 903 without a job finishes
    // at its last change (an offset is read as such); the order is by time;
    // a merge request without merge time is left out.
    let found: Vec<(u64, i64, Vec<i64>)> = read
        .deployments
        .iter()
        .map(|d| (d.id, d.deployment.finished_at, d.deployment.merged_at.clone()))
        .collect();
    assert_eq!(
        found,
        [
            (901, at("2026-11-02T10:00:00Z"), vec![at("2026-11-01T10:00:00Z")]),
            (902, at("2026-11-09T09:00:00Z"), vec![at("2026-11-09T07:00:00Z")]),
            (903, at("2026-11-16T10:00:00Z"), vec![]),
        ]
    );
    assert!(read.deployments.iter().all(|d| d.environment == "production"));
    assert!(!read.more);
    // Staging and the review app are not asked for.
    assert!(
        gitlab
            .seen()
            .iter()
            .all(|key| !key.contains("environment=staging") && !key.contains("review"))
    );
}

// req: KPI-01.1
#[test]
fn a_project_reads_its_incidents_with_readable_times() {
    let (_, read) = portal();
    let incidents: Vec<(u64, Option<i64>)> = read.incidents.iter().map(|i| (i.id, i.incident.closed_at)).collect();
    assert_eq!(incidents, [(8001, Some(at("2026-11-10T10:30:00Z"))), (8002, None)]);
}

#[test]
fn a_project_without_deployments_reads_empty() {
    let read = block_on(read_project(&Recorded::cassette(), 103, AFTER, AFTER)).expect("read");
    assert_eq!(read, ProjectRead::default());
}

#[test]
fn more_than_the_limit_waits_for_the_next_run_oldest_first() {
    let many: Vec<_> = (0..=MAX_DEPLOYMENTS as u64)
        .map(|n| json!({ "id": 10_000 + n, "updated_at": format!("2026-10-01T00:{:02}:{:02}Z", n / 60, n % 60) }))
        .rev()
        .collect();
    let mut gitlab = Recorded::new(Vec::new())
        .with(
            "/api/v4/projects/5/environments?per_page=100&page=1",
            200,
            json!([{ "id": 1, "name": "production", "state": "available" }]),
        )
        .with(&deployments(5, "production", AFTER).page(1).target(), 200, json!(many))
        .with(&incidents(5, AFTER).page(1).target(), 200, json!([]));
    for n in 0..MAX_DEPLOYMENTS as u64 {
        gitlab = gitlab.with(&shipped(5, 10_000 + n).page(1).target(), 200, json!([]));
    }
    let read = block_on(read_project(&gitlab, 5, AFTER, AFTER)).expect("read");
    assert!(read.more);
    assert_eq!(read.deployments.len(), MAX_DEPLOYMENTS);
    assert_eq!(read.deployments[0].id, 10_000);
    assert_eq!(
        read.deployments.last().map(|d| d.id),
        Some(10_000 + MAX_DEPLOYMENTS as u64 - 1)
    );
}

#[test]
fn a_refused_list_fails_the_project() {
    let gitlab = Recorded::new(Vec::new()).with("/api/v4/projects/6/environments?per_page=100&page=1", 403, json!({}));
    assert_eq!(
        block_on(read_project(&gitlab, 6, AFTER, AFTER)),
        Err(Failure::Refused(403))
    );
    let shipped_refused = Recorded::cassette().with(
        "/api/v4/projects/101/deployments/901/merge_requests?per_page=100&page=1",
        404,
        json!({}),
    );
    assert!(matches!(
        block_on(read_project(&shipped_refused, 101, AFTER, AFTER)),
        Err(Failure::NotFound(_))
    ));
}
