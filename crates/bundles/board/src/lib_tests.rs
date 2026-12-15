use super::{
    BoardError, CARDS, Column, KEY, MAX_COLUMNS, MAX_NAME_CHARS, MAX_WIP, Part, Wip, check_columns, check_drop,
    default_columns, is_closed, place, state_after,
};

fn column(name: &str, wip: Option<u32>, split: bool, done: bool) -> Column {
    Column {
        name: name.to_owned(),
        wip_limit: wip,
        split,
        done,
    }
}

#[test]
fn the_key_and_limits() {
    assert_eq!(KEY, "board");
    assert_eq!((MAX_COLUMNS, MAX_NAME_CHARS, MAX_WIP, CARDS), (100, 60, 999, 500));
}

#[test]
fn parts_have_keys_labels_and_board_order() {
    assert_eq!(Part::ALL, [Part::Doing, Part::Done]);
    assert_eq!((Part::Doing.key(), Part::Done.key()), ("doing", "done"));
    assert_eq!((Part::Doing.label(), Part::Done.label()), ("in Arbeit", "fertig"));
    assert_eq!(Part::parse("doing"), Some(Part::Doing));
    assert_eq!(Part::parse("done"), Some(Part::Done));
    assert_eq!(Part::parse("Done"), None);
}

// req: BRD-03.1
#[test]
fn only_a_split_column_has_both_sub_columns() {
    let split = column("In Arbeit", None, true, false);
    assert_eq!(split.parts(), &[Part::Doing, Part::Done]);
    assert_eq!(Column::plain("Bereit", false).parts(), &[Part::Doing]);
    assert_eq!(split.step_name(Part::Done), "In Arbeit (fertig)");
    assert_eq!(split.step_name(Part::Doing), "In Arbeit");
    assert_eq!(Column::plain("Bereit", false).step_name(Part::Done), "Bereit");
}

#[test]
fn a_new_board_has_ready_in_progress_split_with_limit_and_done() {
    let columns = default_columns();
    assert_eq!(
        columns,
        [
            column("Bereit", None, false, false),
            column("In Arbeit", Some(3), true, false),
            column("Erledigt", None, false, true),
        ]
    );
    assert_eq!(check_columns(columns.clone()), Ok(columns));
}

#[test]
fn definitions_are_trimmed_and_checked() {
    let checked = check_columns(vec![
        column("  Offen ", Some(1), false, false),
        column("Fertig", Some(MAX_WIP), false, true),
    ]);
    assert_eq!(
        checked,
        Ok(vec![
            column("Offen", Some(1), false, false),
            column("Fertig", Some(999), false, true)
        ])
    );
    assert_eq!(check_columns(vec![]), Err(BoardError::ColumnCount));
    let mut many: Vec<Column> = (0..MAX_COLUMNS)
        .map(|n| column(&format!("S{n}"), None, false, n == 0))
        .collect();
    assert!(check_columns(many.clone()).is_ok());
    many.push(column("zu viel", None, false, false));
    assert_eq!(check_columns(many), Err(BoardError::ColumnCount));
}

#[test]
fn names_limits_and_kinds_of_columns_are_checked() {
    let long = "x".repeat(MAX_NAME_CHARS);
    assert!(
        check_columns(vec![
            column(&long, None, false, false),
            column("Fertig", None, false, true)
        ])
        .is_ok()
    );
    let longer = "ä".repeat(MAX_NAME_CHARS + 1);
    for name in ["   ", longer.as_str()] {
        assert_eq!(
            check_columns(vec![
                column(name, None, false, false),
                column("Fertig", None, false, true)
            ]),
            Err(BoardError::Name)
        );
    }
    assert_eq!(
        check_columns(vec![
            column("Offen", None, false, false),
            column(" offen", None, false, true)
        ]),
        Err(BoardError::Duplicate("offen".to_owned()))
    );
    for limit in [0, MAX_WIP + 1] {
        assert_eq!(
            check_columns(vec![
                column("Offen", Some(limit), false, false),
                column("Fertig", None, false, true)
            ]),
            Err(BoardError::Wip)
        );
    }
    assert_eq!(
        check_columns(vec![column("Fertig", None, false, true)]),
        Err(BoardError::NoOpenColumn)
    );
    assert_eq!(
        check_columns(vec![column("Offen", None, false, false)]),
        Err(BoardError::NoDoneColumn)
    );
}

#[test]
fn refusals_are_unprocessable_except_a_full_column() {
    assert_eq!(BoardError::Name.status(), 422);
    assert_eq!(BoardError::NoParts("A".to_owned()).status(), 422);
    let full = BoardError::WipFull {
        name: "In Arbeit".to_owned(),
        limit: 3,
    };
    assert_eq!(full.status(), 409);
    assert_eq!(full.to_string(), "Die Spalte „In Arbeit“ ist voll: WIP-Grenze 3.");
}

#[test]
fn only_closed_is_closed() {
    assert!(is_closed("closed"));
    assert!(!is_closed("opened"));
    assert!(!is_closed("reopened"));
}

// req: BRD-05.4
#[test]
fn a_card_stands_where_it_was_put_while_its_state_agrees() {
    let columns = default_columns();
    // Never placed: open work in the first open column, done in the first done one.
    assert_eq!(place(&columns, "opened", None), Some((0, Part::Doing)));
    assert_eq!(place(&columns, "closed", None), Some((2, Part::Doing)));
    // Placed: stays, with its part.
    assert_eq!(place(&columns, "opened", Some((1, Part::Done))), Some((1, Part::Done)));
    // A part the column no longer has falls back to "in Arbeit".
    assert_eq!(place(&columns, "opened", Some((0, Part::Done))), Some((0, Part::Doing)));
    // Closed or reopened in GitLab: the card moves to a column that agrees.
    assert_eq!(
        place(&columns, "closed", Some((1, Part::Doing))),
        Some((2, Part::Doing))
    );
    assert_eq!(
        place(&columns, "opened", Some((2, Part::Doing))),
        Some((0, Part::Doing))
    );
    // A column that is gone.
    assert_eq!(
        place(&columns, "opened", Some((7, Part::Doing))),
        Some((0, Part::Doing))
    );
    // No column fits (only possible for an unchecked definition).
    assert_eq!(place(&[Column::plain("Fertig", true)], "opened", None), None);
}

// req: BRD-04.1
#[test]
fn the_header_shows_count_and_limit_and_marks_a_column_over_it() {
    let at = Wip {
        count: 3,
        limit: Some(3),
    };
    assert_eq!(at.label(), "3 von 3");
    assert!(!at.over());
    let over = Wip {
        count: 4,
        limit: Some(3),
    };
    assert!(over.over());
    let free = Wip { count: 12, limit: None };
    assert_eq!(free.label(), "12");
    assert!(!free.over());
}

// req: BRD-04.2
#[test]
fn a_drop_into_a_full_column_is_refused() {
    let doing = column("In Arbeit", Some(2), true, false);
    assert_eq!(check_drop(&doing, Part::Doing, 1), Ok(()));
    assert_eq!(check_drop(&doing, Part::Done, 0), Ok(()));
    assert_eq!(
        check_drop(&doing, Part::Doing, 2),
        Err(BoardError::WipFull {
            name: "In Arbeit".to_owned(),
            limit: 2
        })
    );
    let free = Column::plain("Bereit", false);
    assert_eq!(check_drop(&free, Part::Doing, 10_000), Ok(()));
    assert_eq!(
        check_drop(&free, Part::Done, 0),
        Err(BoardError::NoParts("Bereit".to_owned()))
    );
}

// req: BRD-05.4
#[test]
fn a_move_into_or_out_of_a_done_column_changes_the_gitlab_state() {
    let open = Column::plain("Bereit", false);
    let done = Column::plain("Erledigt", true);
    assert_eq!(state_after("opened", &done), Some("closed"));
    assert_eq!(state_after("closed", &open), Some("opened"));
    assert_eq!(state_after("opened", &open), None);
    assert_eq!(state_after("closed", &done), None);
}
