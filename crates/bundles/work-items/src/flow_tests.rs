use super::{Step, flow};

const HOUR: i64 = 3_600_000;

fn step(hours: i64, column: &str) -> Step {
    Step {
        at_ms: hours * HOUR,
        column: column.to_owned(),
    }
}

#[test]
fn an_open_item_flows_until_now() {
    let result = flow(&[step(0, "opened")], 5 * HOUR);
    assert_eq!(result.per_column, [("opened".to_owned(), 5 * HOUR)]);
    assert_eq!(result.flow_ms, 5 * HOUR);
    assert_eq!(result.waiting_ms, 0);
    assert_eq!(result.efficiency_percent, Some(100));
    assert!(!result.done);
}

#[test]
fn a_closed_item_stops_flowing_when_done() {
    let result = flow(&[step(0, "opened"), step(3, "closed")], 10 * HOUR);
    assert_eq!(
        result.per_column,
        [("opened".to_owned(), 3 * HOUR), ("closed".to_owned(), 0)]
    );
    assert_eq!(result.flow_ms, 3 * HOUR);
    assert!(result.done);
}

#[test]
fn reopening_continues_the_flow_and_sums_each_column() {
    let steps = [
        step(0, "opened"),
        step(2, "closed"),
        step(4, "opened"),
        step(5, "closed"),
    ];
    let result = flow(&steps, 9 * HOUR);
    assert_eq!(
        result.per_column,
        [("opened".to_owned(), 3 * HOUR), ("closed".to_owned(), 0)]
    );
    assert_eq!(result.flow_ms, 5 * HOUR);
    assert!(result.done);
}

#[test]
fn waiting_columns_lower_the_efficiency() {
    let steps = [
        step(0, "In Arbeit"),
        step(1, "Blockiert"),
        step(4, "In Arbeit"),
        step(5, "Erledigt"),
    ];
    let result = flow(&steps, 8 * HOUR);
    assert_eq!(result.waiting_ms, 3 * HOUR);
    assert_eq!(result.flow_ms, 5 * HOUR);
    assert_eq!(result.efficiency_percent, Some(40));
    assert_eq!(
        result.per_column,
        [
            ("In Arbeit".to_owned(), 2 * HOUR),
            ("Blockiert".to_owned(), 3 * HOUR),
            ("Erledigt".to_owned(), 0)
        ]
    );
    for waiting in super::WAITING {
        assert_eq!(flow(&[step(0, waiting)], HOUR).efficiency_percent, Some(0), "{waiting}");
    }
}

#[test]
fn no_history_or_no_time_has_no_efficiency() {
    let empty = flow(&[], HOUR);
    assert_eq!(empty.flow_ms, 0);
    assert_eq!(empty.efficiency_percent, None);
    assert_eq!(empty.per_column, Vec::<(String, i64)>::new());
    assert!(!empty.done);
    let instant = flow(&[step(1, "opened")], HOUR);
    assert_eq!(instant.efficiency_percent, None);
}

#[test]
fn steps_out_of_order_never_count_negative_time() {
    let result = flow(&[step(5, "opened"), step(2, "waiting")], 6 * HOUR);
    assert!(result.per_column.iter().all(|(_, spent)| *spent >= 0));
    assert!(result.flow_ms >= 0 && result.waiting_ms >= 0);
}
