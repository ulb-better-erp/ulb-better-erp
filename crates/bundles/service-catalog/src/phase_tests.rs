use crate::phase::{LAST_POINT, Phase, Retirement, STATUSES, status};

// req: SVC-01.1
#[test]
fn five_phases_with_a_decision_point_between_each_two() {
    let labels: Vec<&str> = Phase::ALL.iter().map(|phase| phase.label()).collect();
    assert_eq!(
        labels,
        ["Idee", "Konkretisieren", "Konzipieren", "Implementieren", "Betreiben"]
    );
    let numbers: Vec<u8> = Phase::ALL.iter().map(|phase| phase.number()).collect();
    assert_eq!(numbers, [1, 2, 3, 4, 5]);
    let points: Vec<Option<u8>> = Phase::ALL.iter().map(|phase| phase.decision_point()).collect();
    assert_eq!(points, [Some(1), Some(2), Some(3), Some(LAST_POINT), None]);
    for pair in Phase::ALL.windows(2) {
        assert_eq!(pair[0].next(), Some(pair[1]));
        assert!(pair[0] < pair[1]);
    }
    assert_eq!(Phase::Operate.next(), None);
}

#[test]
fn phases_and_retirements_are_stored_under_their_keys() {
    for phase in Phase::ALL {
        assert_eq!(Phase::parse(phase.key()), Some(phase));
    }
    assert_eq!(
        Phase::ALL.map(Phase::key),
        ["idea", "concretise", "design", "implement", "operate"]
    );
    assert_eq!(Phase::parse("Idee"), None);
    for retirement in [Retirement::Announced, Retirement::Retired] {
        assert_eq!(Retirement::parse(retirement.key()), Some(retirement));
    }
    assert_eq!(Retirement::parse("gone"), None);
    assert_eq!(Retirement::Announced.key(), "announced");
    assert_eq!(Retirement::Retired.key(), "retired");
}

// req: SVC-06.1
#[test]
fn the_status_of_the_data_set_follows_from_the_phase() {
    for phase in &Phase::ALL[..4] {
        assert_eq!(status(*phase, None), Ok("In Vorbereitung"));
        assert_eq!(
            status(*phase, Some(Retirement::Announced)),
            Err(format!(
                "only an operated service ends; this one is in phase {}",
                phase.label()
            ))
        );
        assert!(status(*phase, Some(Retirement::Retired)).is_err());
    }
    assert_eq!(status(Phase::Operate, None), Ok("Aktiv"));
    assert_eq!(status(Phase::Operate, Some(Retirement::Announced)), Ok("Abgekündigt"));
    assert_eq!(status(Phase::Operate, Some(Retirement::Retired)), Ok("Außer Betrieb"));
    assert_eq!(STATUSES, ["In Vorbereitung", "Aktiv", "Abgekündigt", "Außer Betrieb"]);
}

// req: SVC-03.1
#[test]
fn every_phase_with_a_decision_point_has_two_sub_columns_and_ready_raises_it() {
    use crate::phase::{Step, ready_point};
    assert_eq!(Step::ALL.map(Step::label), ["in Arbeit", "bereit"]);
    for step in Step::ALL {
        assert_eq!(Step::parse(step.key()), Some(step));
    }
    assert_eq!(Step::parse("done"), None);
    for phase in &Phase::ALL[..4] {
        assert_eq!(ready_point(*phase, Step::Working), Ok(phase.number()));
        assert_eq!(
            ready_point(*phase, Step::Ready),
            Err(format!("the draft waits for decision point {} already", phase.number()))
        );
    }
    assert_eq!(
        ready_point(Phase::Operate, Step::Working),
        Err("phase Betreiben has no decision point ahead".to_owned())
    );
}

// req: SVC-04.1
#[test]
fn an_approved_draft_moves_to_the_next_phase_and_back_to_work() {
    use crate::phase::{Step, after_approval};
    for pair in Phase::ALL.windows(2) {
        assert_eq!(after_approval(pair[0], Step::Ready), Ok((pair[1], Step::Working)));
        assert_eq!(
            after_approval(pair[0], Step::Working),
            Err("only a draft in \"bereit\" passes its decision point".to_owned())
        );
    }
    assert!(after_approval(Phase::Operate, Step::Ready).is_err());
}
