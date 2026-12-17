use ulb_core::org::roles::{Actor, Grant};
use ulb_core::org::{Kind, OrgTree, Unit, UnitId};

use super::*;

const DEPARTMENT: UnitId = 1;
const TEAM: UnitId = 2;
const OTHER_TEAM: UnitId = 3;
const WRITE: &str = "strategy_okr.write";

fn tree() -> OrgTree {
    let kind = |key: &str| Kind {
        key: key.into(),
        label: key.into(),
        isolated: false,
        owns_services: false,
    };
    let unit = |id, parent, kind: &str| Unit {
        id,
        parent,
        kind: kind.into(),
    };
    OrgTree::new(
        vec![kind("department"), kind("team")],
        vec![
            unit(DEPARTMENT, None, "department"),
            unit(TEAM, Some(DEPARTMENT), "team"),
            unit(OTHER_TEAM, Some(DEPARTMENT), "team"),
        ],
        Vec::new(),
    )
    .unwrap()
}

fn period(text: &str) -> Period {
    Period::parse(text).unwrap()
}

// req: STR-08.1
#[test]
fn the_whole_team_and_its_heads_check_in_but_no_other_team() {
    let tree = tree();
    let member = Actor {
        units: vec![TEAM],
        grants: Vec::new(),
    };
    let head = Actor {
        units: vec![DEPARTMENT],
        grants: vec![Grant {
            scope: DEPARTMENT,
            owner: DEPARTMENT,
            permissions: [WRITE.to_owned()].into(),
        }],
    };
    assert!(may_check_in(&tree, &member, WRITE, TEAM));
    assert!(!may_check_in(&tree, &member, WRITE, OTHER_TEAM));
    assert!(!may_check_in(&tree, &member, WRITE, DEPARTMENT));
    assert!(may_check_in(&tree, &head, WRITE, TEAM));
    assert!(may_check_in(&tree, &head, WRITE, OTHER_TEAM));
}

// req: STR-08.1
#[test]
fn the_trend_shows_the_last_value_its_change_and_staleness() {
    let day = 86_400;
    let now = 100 * day;
    assert_eq!(
        trend(&[], now),
        Trend {
            last: None,
            change: None,
            stale: true
        }
    );
    assert_eq!(
        trend(&[(3.0, now - day)], now),
        Trend {
            last: Some(3.0),
            change: None,
            stale: false
        }
    );
    let moved = trend(&[(3.0, now - 20 * day), (5.0, now - 14 * day)], now);
    assert_eq!(moved.last, Some(5.0));
    assert_eq!(moved.change, Some(2.0));
    assert!(!moved.stale, "exactly 14 days is not stale yet");
    assert!(trend(&[(5.0, now - 14 * day - 1)], now).stale);
}

#[test]
fn notes_are_trimmed_bounded_and_free_of_control_characters() {
    assert_eq!(note("  Läuft gut\nweiter so  ").unwrap(), "Läuft gut\nweiter so");
    assert_eq!(note("").unwrap(), "");
    assert_eq!(note(&"x".repeat(MAX_NOTE_CHARS)).unwrap().len(), MAX_NOTE_CHARS);
    assert_eq!(note(&"x".repeat(MAX_NOTE_CHARS + 1)), Err(OkrError::Note));
    assert_eq!(note("a\u{0}b"), Err(OkrError::Note));
}

// req: STR-10.1
#[test]
fn a_planned_quarter_lies_inside_the_objectives_period() {
    assert_eq!(quarters(period("2027")).len(), 4);
    assert_eq!(quarters(period("2027-H1")), vec![period("2027-Q1"), period("2027-Q2")]);
    assert_eq!(quarters(period("2027-H2")), vec![period("2027-Q3"), period("2027-Q4")]);
    assert_eq!(quarters(period("2027-Q2")), vec![period("2027-Q2")]);
    assert_eq!(quarter(" ", period("2027")), Ok(None));
    assert_eq!(quarter("2027-Q3", period("2027-H2")), Ok(Some(period("2027-Q3"))));
    for wrong in ["2027-Q1", "2028-Q3", "2027-H2", "2027", "Q3", "morgen"] {
        assert_eq!(quarter(wrong, period("2027-H2")), Err(OkrError::Quarter), "{wrong}");
    }
}

// req: STR-09.1
#[test]
fn work_items_are_named_by_their_ids_once_and_bounded() {
    let ids = |list: &[&str]| list.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    assert_eq!(item_numbers(&ids(&["WI-12", " WI-3 ", "WI-12"]), "WI"), Ok(vec![12, 3]));
    assert_eq!(item_numbers(&ids(&[]), "WI"), Ok(vec![]));
    for wrong in ["OKR-1", "WI-0", "WI-", "12", "wi-12"] {
        assert_eq!(item_numbers(&ids(&[wrong]), "WI"), Err(OkrError::Items), "{wrong}");
    }
    let many: Vec<String> = (1..=MAX_ITEMS as u64 + 1).map(|n| format!("WI-{n}")).collect();
    assert_eq!(item_numbers(&many, "WI"), Err(OkrError::TooMany(MAX_ITEMS)));
    assert_eq!(item_numbers(&many[..MAX_ITEMS], "WI").unwrap().len(), MAX_ITEMS);
}
