use ulb_core::org::roles::{Actor, Grant};
use ulb_core::org::{Kind, OrgTree, Unit, UnitId};

use super::*;

const ROOT: UnitId = 1;
const DIVISION: UnitId = 2;
const DEPARTMENT: UnitId = 3;
const TEAM: UnitId = 4;
const KEY: &str = "metrics_reports.release";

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
        vec![kind("unit")],
        vec![
            unit(ROOT, None, "unit"),
            unit(DIVISION, Some(ROOT), "unit"),
            unit(DEPARTMENT, Some(DIVISION), "unit"),
            unit(TEAM, Some(DEPARTMENT), "unit"),
        ],
        Vec::new(),
    )
    .unwrap()
}

fn head(unit: UnitId) -> Actor {
    Actor {
        units: vec![unit],
        grants: vec![Grant {
            scope: unit,
            owner: ROOT,
            permissions: [KEY.to_owned()].into(),
        }],
    }
}

fn period(text: &str) -> Period {
    Period::parse(text).unwrap()
}

#[test]
fn periods_are_half_years_or_years() {
    assert_eq!(period("2027").to_string(), "2027");
    assert_eq!(period("2027-H2").to_string(), "2027-H2");
    assert_eq!(period("2027-H1").label(), "1. Halbjahr 2027");
    assert_eq!(period("2027").label(), "Jahr 2027");
    for wrong in ["27", "02027", "2027-Q1", "2027-H3", "1999", "2101", "abcd", "2027-"] {
        assert_eq!(Period::parse(wrong), Err(ReportError::Period), "{wrong}");
    }
}

#[test]
fn a_period_begins_and_the_recent_ones_are_offered() {
    assert!(period("2027-H2").begun(2027, 7));
    assert!(!period("2027-H2").begun(2027, 6));
    assert!(period("2027").begun(2027, 1));
    assert!(!period("2028").begun(2027, 12));
    let keys: Vec<String> = Period::recent(2027, 3).iter().map(ToString::to_string).collect();
    assert_eq!(keys, ["2027-H1", "2027", "2026-H2", "2026-H1", "2026"]);
}

// req: KPI-04.1
#[test]
fn each_level_sees_reports_at_its_own_rhythm() {
    let tree = tree();
    assert_eq!(Level::of(&tree, &head(DEPARTMENT), KEY, DEPARTMENT), Some(Level::Head));
    assert_eq!(Level::of(&tree, &head(DIVISION), KEY, DEPARTMENT), Some(Level::Above));
    assert_eq!(Level::of(&tree, &head(ROOT), KEY, DEPARTMENT), Some(Level::Top));
    assert_eq!(Level::of(&tree, &head(TEAM), KEY, DEPARTMENT), None);
    let member = Actor {
        units: vec![DEPARTMENT],
        grants: Vec::new(),
    };
    assert_eq!(Level::of(&tree, &member, KEY, DEPARTMENT), None);
    // The nearest grant counts: a head of the department who also holds the key at the root.
    let both = Actor {
        units: vec![DEPARTMENT, ROOT],
        grants: [head(ROOT).grants, head(DEPARTMENT).grants].concat(),
    };
    assert_eq!(Level::of(&tree, &both, KEY, DEPARTMENT), Some(Level::Head));
}

// req: KPI-04.1
#[test]
fn each_level_sees_its_periods() {
    let (half, year) = (period("2027-H1"), period("2027"));
    assert!(Level::Head.sees(half, false) && Level::Head.sees(year, false));
    assert!(!Level::Above.sees(half, false) && Level::Above.sees(half, true) && Level::Above.sees(year, true));
    assert!(!Level::Top.sees(year, false) && !Level::Top.sees(half, true) && Level::Top.sees(year, true));
    assert!(Level::Above.sees_pending(half) && Level::Top.sees_pending(year) && !Level::Top.sees_pending(half));
}

// req: KPI-05.1
#[test]
fn only_the_head_of_the_unit_itself_releases() {
    let tree = tree();
    let today = (2027, 8);
    assert_eq!(
        check_release(&tree, &head(DEPARTMENT), KEY, DEPARTMENT, period("2027-H1"), today),
        Ok(())
    );
    for above in [DIVISION, ROOT] {
        assert_eq!(
            check_release(&tree, &head(above), KEY, DEPARTMENT, period("2027-H1"), today),
            Err(ReportError::NotHead)
        );
    }
    assert_eq!(
        check_release(&tree, &head(TEAM), KEY, DEPARTMENT, period("2027-H1"), today),
        Err(ReportError::NotHead)
    );
    assert_eq!(
        check_release(&tree, &head(DEPARTMENT), KEY, DEPARTMENT, period("2028"), today),
        Err(ReportError::Future)
    );
    // A grant on the unit without membership that reaches it does not count either.
    let outsider = Actor {
        units: vec![TEAM],
        grants: head(DEPARTMENT).grants,
    };
    assert!(!may_release(&tree, &outsider, KEY, ROOT));
}
