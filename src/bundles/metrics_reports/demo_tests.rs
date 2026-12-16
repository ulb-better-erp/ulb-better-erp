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
