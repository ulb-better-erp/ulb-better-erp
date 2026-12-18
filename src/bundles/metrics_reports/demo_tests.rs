use super::*;

#[test]
fn the_demo_deliveries_read_like_a_busy_and_a_quiet_service() {
    use ulb_bundle_metrics_reports::dora::{Cadence, compute};
    let now = 1_800_000_000_000;
    let catalog = deliveries(0, 9101, now);
    let viewer = deliveries(1, 9102, now);
    let dora = |read: &ProjectRead| {
        let deployments: Vec<Deployment> = read.deployments.iter().map(|d| d.deployment.clone()).collect();
        let incidents: Vec<Incident> = read.incidents.iter().map(|i| i.incident).collect();
        compute(now, &deployments, &incidents)
    };
    assert_eq!(dora(&catalog).frequency.cadence, Cadence::PerWeek(2));
    assert_eq!(dora(&catalog).change_failure.map(|rate| rate.incidents), Some(4));
    assert_eq!(dora(&viewer).frequency.cadence, Cadence::PerMonth(3));
    assert_eq!(dora(&viewer).change_failure.map(|rate| rate.percent), Some(0));
}

/// Hours between two stamps.
fn hours(later: i64, earlier: i64) -> i64 {
    (later - earlier) / HOUR
}

#[test]
fn every_demo_delivery_stands_where_its_formula_puts_it() {
    // Pinned deliveries, so the page shows the same history after every
    // seed: deployment n of the catalog finishes n * 3 days (one more for
    // an odd n) and two hours before the seed, and ships n % 3 + 1 merge
    // requests merged 20 + 30 k + 7 (n % 5) hours earlier; the viewer
    // deploys every ten days.
    let now = 1_800_000_000_000;
    let catalog = deliveries(0, 9101, now);
    let viewer = deliveries(1, 9102, now);
    assert_eq!((catalog.deployments.len(), viewer.deployments.len()), (26, 9));
    let shape = |read: &ProjectRead, n: usize| {
        let deployment = &read.deployments[n];
        let finished = deployment.deployment.finished_at;
        let merged: Vec<i64> = deployment
            .deployment
            .merged_at
            .iter()
            .map(|merged| hours(finished, *merged))
            .collect();
        (
            deployment.id,
            deployment.environment.clone(),
            hours(now, finished),
            merged,
        )
    };
    assert_eq!(
        shape(&catalog, 13),
        (9_101_013, PRODUCTION.to_owned(), 40 * 24 + 2, vec![41, 71])
    );
    assert_eq!(
        shape(&catalog, 10),
        (9_101_010, PRODUCTION.to_owned(), 30 * 24 + 2, vec![20, 50])
    );
    assert_eq!(
        shape(&catalog, 8),
        (9_101_008, PRODUCTION.to_owned(), 24 * 24 + 2, vec![41, 71, 101])
    );
    assert_eq!(
        shape(&viewer, 7),
        (9_102_007, PRODUCTION.to_owned(), 71 * 24 + 2, vec![34, 64])
    );
    // One incident after every seventh deployment of the catalog, from the
    // fourth on: opened an hour after it, closed n % 3 + 2 hours later.
    let incidents: Vec<(u64, i64, Option<i64>)> = catalog
        .incidents
        .iter()
        .map(|read| {
            let opened = read.incident.opened_at;
            (
                read.id,
                hours(now, opened),
                read.incident.closed_at.map(|closed| hours(closed, opened)),
            )
        })
        .collect();
    assert_eq!(
        incidents,
        [
            (9_101_503, 3 * 3 * 24 + 24 + 1, Some(2)),
            (9_101_510, 30 * 24 + 1, Some(3)),
            (9_101_517, (17 * 3 + 1) * 24 + 1, Some(4)),
            (9_101_524, 24 * 3 * 24 + 1, Some(2)),
        ]
    );
    assert!(viewer.incidents.is_empty());
}
