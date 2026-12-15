use super::*;

#[test]
fn every_status_parses_from_its_stored_value() {
    for status in Status::ALL {
        assert_eq!(Status::parse(status.as_str()), Some(status));
    }
    assert_eq!(Status::parse("New"), None);
    assert_eq!(Status::parse(""), None);
    assert_eq!(status_values(), ["new", "open", "waiting", "resolved", "closed"]);
}

#[test]
fn only_resolved_and_closed_are_done() {
    let done: Vec<Status> = Status::ALL.into_iter().filter(|status| status.is_done()).collect();
    assert_eq!(done, [Status::Resolved, Status::Closed]);
}

// req: TKT-05.3
#[test]
fn a_deadline_set_by_hand_wins_over_the_sla() {
    assert_eq!(deadline(None, None), None);
    assert_eq!(
        deadline(None, Some(10)),
        Some(Deadline {
            at: 10,
            source: DeadlineSource::Sla
        })
    );
    assert_eq!(
        deadline(Some(5), Some(10)),
        Some(Deadline {
            at: 5,
            source: DeadlineSource::Manual
        })
    );
    assert_eq!(
        deadline(Some(20), None),
        Some(Deadline {
            at: 20,
            source: DeadlineSource::Manual
        })
    );
}

#[test]
fn a_ticket_is_overdue_only_after_its_deadline_while_not_done() {
    let due = deadline(None, Some(100));
    assert!(!is_overdue(due, Status::Open, 100));
    assert!(is_overdue(due, Status::Open, 101));
    assert!(is_overdue(due, Status::New, 101));
    assert!(is_overdue(due, Status::Waiting, 101));
    assert!(!is_overdue(due, Status::Resolved, 101));
    assert!(!is_overdue(due, Status::Closed, 101));
    assert!(!is_overdue(None, Status::Open, i64::MAX));
}

#[test]
fn a_deadline_lies_between_the_ticket_and_a_year_after() {
    let day = 86_400;
    assert_eq!(check_deadline(1_000, 1_000), Ok(1_000));
    assert_eq!(check_deadline(999, 1_000), Err(DeadlineError::BeforeCreation));
    let last = 1_000 + MAX_DEADLINE_DAYS * day;
    assert_eq!(check_deadline(last, 1_000), Ok(last));
    assert_eq!(check_deadline(last + 1, 1_000), Err(DeadlineError::TooFar));
    assert_eq!(
        DeadlineError::TooFar.to_string(),
        "Die Frist liegt mehr als 366 Tage nach dem Eingang des Tickets."
    );
}

#[test]
fn internal_notes_are_the_teams_only() {
    assert!(reads_entry(true, true));
    assert!(reads_entry(true, false));
    assert!(reads_entry(false, false));
    assert!(!reads_entry(false, true));
}

#[test]
fn status_and_source_serialize_as_stored() {
    assert_eq!(serde_json::to_value(Status::Waiting).unwrap(), "waiting");
    assert_eq!(serde_json::to_value(DeadlineSource::Manual).unwrap(), "manual");
}
