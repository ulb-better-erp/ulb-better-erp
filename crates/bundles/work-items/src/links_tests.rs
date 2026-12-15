use super::{LinkError, LinkKind, MAX_LINKS, Row, Stored, check_new, is_blocked, row, seen_from};

// req: WI-05.1
#[test]
fn kinds_have_the_keys_of_both_doors() {
    let keys: Vec<&str> = LinkKind::ALL.iter().map(|kind| kind.key()).collect();
    assert_eq!(keys, ["blocks", "is_blocked_by", "relates_to"]);
    for kind in LinkKind::ALL {
        assert_eq!(LinkKind::parse(kind.key()), Some(kind));
        assert_eq!(kind.to_string(), kind.key());
    }
    assert_eq!(LinkKind::parse("duplicates"), None);
    assert_eq!(Stored::parse("blocks"), Some(Stored::Blocks));
    assert_eq!(Stored::parse("relates"), Some(Stored::Relates));
    assert_eq!(Stored::parse("relates_to"), None);
}

#[test]
fn a_link_is_stored_once_whichever_side_makes_it() {
    assert_eq!(row(1, 2, LinkKind::Blocks), row(2, 1, LinkKind::IsBlockedBy));
    assert_eq!(
        row(1, 2, LinkKind::Blocks),
        Ok(Row {
            from: 1,
            to: 2,
            kind: Stored::Blocks
        })
    );
    assert_eq!(row(5, 3, LinkKind::RelatesTo), row(3, 5, LinkKind::RelatesTo));
    assert_eq!(
        row(5, 3, LinkKind::RelatesTo),
        Ok(Row {
            from: 3,
            to: 5,
            kind: Stored::Relates
        })
    );
    assert_eq!(row(4, 4, LinkKind::RelatesTo), Err(LinkError::SelfLink));
}

#[test]
fn each_side_sees_the_link_its_way() {
    let blocks = Row {
        from: 1,
        to: 2,
        kind: Stored::Blocks,
    };
    assert_eq!(seen_from(1, blocks), Some((2, LinkKind::Blocks)));
    assert_eq!(seen_from(2, blocks), Some((1, LinkKind::IsBlockedBy)));
    assert_eq!(seen_from(3, blocks), None);
    let relates = Row {
        from: 1,
        to: 2,
        kind: Stored::Relates,
    };
    assert_eq!(seen_from(1, relates), Some((2, LinkKind::RelatesTo)));
    assert_eq!(seen_from(2, relates), Some((1, LinkKind::RelatesTo)));
    assert_eq!(seen_from(3, relates), None);
    // Every kind made on one side reads back the same on that side.
    for kind in LinkKind::ALL {
        let stored = row(7, 9, kind).expect("row");
        assert_eq!(seen_from(7, stored), Some((9, kind)), "{kind}");
    }
}

#[test]
fn duplicates_cycles_and_too_many_links_are_refused() {
    let blocks = Row {
        from: 1,
        to: 2,
        kind: Stored::Blocks,
    };
    assert_eq!(check_new(&[blocks], blocks), Err(LinkError::Duplicate));
    assert_eq!(
        check_new(
            &[blocks],
            Row {
                from: 2,
                to: 1,
                kind: Stored::Blocks
            }
        ),
        Err(LinkError::Cycle)
    );
    // Relating a blocked pair as well is fine, so is a reverse relation.
    assert_eq!(
        check_new(
            &[blocks],
            Row {
                from: 1,
                to: 2,
                kind: Stored::Relates
            }
        ),
        Ok(())
    );
    let relates = Row {
        from: 1,
        to: 2,
        kind: Stored::Relates,
    };
    assert_eq!(
        check_new(
            &[relates],
            Row {
                from: 2,
                to: 1,
                kind: Stored::Blocks
            }
        ),
        Ok(())
    );
}

#[test]
fn more_than_fifty_links_are_refused() {
    let full: Vec<Row> = (0..MAX_LINKS as u64)
        .map(|n| Row {
            from: 1,
            to: n + 10,
            kind: Stored::Relates,
        })
        .collect();
    assert_eq!(
        check_new(
            &full[..MAX_LINKS - 1],
            Row {
                from: 1,
                to: 3,
                kind: Stored::Relates
            }
        ),
        Ok(())
    );
    assert_eq!(
        check_new(
            &full,
            Row {
                from: 1,
                to: 3,
                kind: Stored::Relates
            }
        ),
        Err(LinkError::TooMany)
    );
}

#[test]
fn only_a_duplicate_is_a_conflict() {
    assert_eq!(LinkError::Duplicate.status(), 409);
    for error in [
        LinkError::SelfLink,
        LinkError::UnknownKind,
        LinkError::TooMany,
        LinkError::Cycle,
    ] {
        assert_eq!(error.status(), 422, "{error}");
        assert!(error.to_string().ends_with('.'));
    }
    assert!(LinkError::TooMany.to_string().contains(&MAX_LINKS.to_string()));
}

#[test]
fn an_item_is_blocked_while_a_blocker_is_not_done() {
    assert!(!is_blocked([]));
    assert!(!is_blocked(["closed", "closed"]));
    assert!(is_blocked(["closed", "opened"]));
    assert!(is_blocked(["reopened"]));
}
