use super::*;

const NOW: i64 = 1_800_000_000_000;
const HOUR: i64 = 3_600_000;

fn deployed(days_ago: i64, merged_hours_before: &[i64]) -> Deployment {
    let finished_at = NOW - days_ago * DAY_MS;
    Deployment {
        finished_at,
        merged_at: merged_hours_before
            .iter()
            .map(|hours| finished_at - hours * HOUR)
            .collect(),
    }
}

fn incident(opened_days_ago: i64, open_hours: Option<i64>) -> Incident {
    let opened_at = NOW - opened_days_ago * DAY_MS;
    Incident {
        opened_at,
        closed_at: open_hours.map(|hours| opened_at + hours * HOUR),
    }
}

// req: KPI-01.1
#[test]
fn the_four_keys_follow_gitlabs_definitions() {
    let deployments = [
        deployed(1, &[2, 30]),
        deployed(8, &[10]),
        deployed(15, &[]),
        deployed(40, &[50, 70, 90]),
        // Outside the window: neither counted nor in a median.
        deployed(WINDOW_DAYS, &[1]),
        deployed(200, &[1]),
    ];
    let incidents = [
        incident(3, Some(2)),
        incident(20, Some(5)),
        incident(30, None),
        // Opened before the window, closed in it: restores, not a failure.
        incident(100, Some(24 * 15)),
        // Neither opened nor closed in the window.
        incident(300, Some(1)),
    ];
    let dora = compute(NOW, &deployments, &incidents);
    assert_eq!(dora.window_days, 90);
    assert_eq!(dora.frequency.deployments, 4);
    // Lead times 2, 10, 30, 50, 70, 90 hours: the lower middle is 30.
    let lead = dora.lead_time.expect("lead time");
    assert_eq!((lead.millis, lead.count), (30 * HOUR, 6));
    assert_eq!(lead.span, Span::HoursTenths(300));
    // 3 incidents opened in the window per 4 deployments.
    assert_eq!(
        dora.change_failure,
        Some(FailureRate {
            percent: 75,
            incidents: 3,
            deployments: 4
        })
    );
    // Restores 2, 5 and 360 hours: median 5.
    let restore = dora.time_to_restore.expect("restore");
    assert_eq!((restore.millis, restore.count), (5 * HOUR, 3));
}

// req: KPI-01.1
#[test]
fn a_key_without_data_is_absent_not_zero() {
    let none = compute(NOW, &[], &[incident(2, None)]);
    assert_eq!(none.frequency.deployments, 0);
    assert_eq!(none.frequency.cadence, Cadence::Rarely);
    assert_eq!(none.lead_time, None);
    assert_eq!(none.change_failure, None);
    assert_eq!(none.time_to_restore, None);
    // No incident at all with deployments is a rate of 0, not absent.
    let calm = compute(NOW, &[deployed(1, &[])], &[]);
    assert_eq!(calm.change_failure.map(|rate| rate.percent), Some(0));
    assert_eq!(calm.lead_time, None);
}

#[test]
fn the_failure_rate_rounds_and_stops_at_100() {
    let three: Vec<Deployment> = (1..=3).map(|day| deployed(day, &[])).collect();
    let one = |n: usize| {
        (0..n)
            .map(|day| incident(i64::try_from(day).unwrap() + 1, None))
            .collect::<Vec<_>>()
    };
    let rate = |incidents: &[Incident]| compute(NOW, &three, incidents).change_failure.unwrap().percent;
    assert_eq!(rate(&one(1)), 33);
    assert_eq!(rate(&one(2)), 67);
    assert_eq!(rate(&one(7)), 100);
}

#[test]
fn the_window_starts_after_its_first_day_and_ends_at_now() {
    let edge = [
        Deployment {
            finished_at: NOW,
            merged_at: vec![NOW + HOUR],
        },
        Deployment {
            finished_at: NOW + 1,
            merged_at: vec![],
        },
        Deployment {
            finished_at: NOW - WINDOW_DAYS * DAY_MS + 1,
            merged_at: vec![],
        },
    ];
    let dora = compute(NOW, &edge, &[]);
    assert_eq!(dora.frequency.deployments, 2);
    // A merge after the deployment (clocks apart) counts as 0, not negative.
    assert_eq!(dora.lead_time.map(|lead| lead.millis), Some(0));
}

#[test]
fn deployments_fall_into_weeks_the_last_ending_now() {
    let deployments = [deployed(0, &[]), deployed(6, &[]), deployed(7, &[]), deployed(89, &[])];
    let weekly = compute(NOW, &deployments, &[]).frequency.weekly;
    assert_eq!(weekly.len(), WEEKS);
    assert_eq!(weekly[WEEKS - 1], 2);
    assert_eq!(weekly[WEEKS - 2], 1);
    // Day 89 lies in the oldest of the 13 weeks (89 / 7 = 12).
    assert_eq!(weekly[0], 1);
    assert_eq!(weekly.iter().sum::<usize>(), 4);
}

// req: KPI-01.2
#[test]
fn a_frequency_reads_as_a_cadence() {
    let cases = [
        ((0, 90), Cadence::Rarely),
        ((2, 90), Cadence::Rarely),
        ((3, 90), Cadence::PerMonth(1)),
        ((6, 90), Cadence::PerMonth(2)),
        ((12, 90), Cadence::PerMonth(4)),
        ((13, 90), Cadence::PerWeek(1)),
        ((26, 90), Cadence::PerWeek(2)),
        ((89, 90), Cadence::PerWeek(7)),
        ((90, 90), Cadence::PerDay(1)),
        ((400, 90), Cadence::PerDay(4)),
        ((5, 0), Cadence::PerDay(5)),
    ];
    let read: Vec<_> = cases
        .iter()
        .map(|((count, days), _)| Cadence::of(*count, *days))
        .collect();
    let expected: Vec<_> = cases.iter().map(|(_, cadence)| *cadence).collect();
    assert_eq!(read, expected);
}

// req: KPI-01.2
#[test]
fn a_duration_reads_as_minutes_hours_or_days() {
    let cases = [
        (-5, Span::Minutes(0)),
        (29_999, Span::Minutes(0)),
        (30_000, Span::Minutes(1)),
        (HOUR - 1, Span::Minutes(60)),
        (HOUR, Span::HoursTenths(10)),
        (5 * HOUR / 2, Span::HoursTenths(25)),
        (2 * DAY_MS - 1, Span::HoursTenths(480)),
        (2 * DAY_MS, Span::DaysTenths(20)),
        (7 * DAY_MS / 2, Span::DaysTenths(35)),
    ];
    let read: Vec<_> = cases.iter().map(|(millis, _)| Span::of(*millis)).collect();
    let expected: Vec<_> = cases.iter().map(|(_, span)| *span).collect();
    assert_eq!(read, expected);
}

#[test]
fn sentences_serialise_with_their_unit() {
    assert_eq!(
        serde_json::to_value(Cadence::PerWeek(2)).unwrap(),
        serde_json::json!({ "unit": "per_week", "count": 2 })
    );
    assert_eq!(
        serde_json::to_value(Cadence::Rarely).unwrap(),
        serde_json::json!({ "unit": "rarely" })
    );
    assert_eq!(
        serde_json::to_value(Span::DaysTenths(35)).unwrap(),
        serde_json::json!({ "unit": "days_tenths", "value": 35 })
    );
}
