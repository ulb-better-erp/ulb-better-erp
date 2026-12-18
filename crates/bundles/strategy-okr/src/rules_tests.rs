use std::collections::BTreeSet;

use ulb_core::org::roles::Grant;
use ulb_core::org::{Kind, OrgTree, Unit, UnitId};

use super::*;

const DIRECTORATE: UnitId = 1;
const DIVISION: UnitId = 2;
const STAFF: UnitId = 3;
const DEPARTMENT: UnitId = 4;
const TEAM: UnitId = 5;
const OTHER_DEPARTMENT: UnitId = 6;

const RELEASE: &str = "strategy_okr.release";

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
        vec![
            kind("directorate"),
            kind("division"),
            kind("staff"),
            kind("department"),
            kind("team"),
        ],
        vec![
            unit(DIRECTORATE, None, "directorate"),
            unit(DIVISION, Some(DIRECTORATE), "division"),
            unit(STAFF, Some(DIRECTORATE), "staff"),
            unit(DEPARTMENT, Some(DIVISION), "department"),
            unit(TEAM, Some(DEPARTMENT), "team"),
            unit(OTHER_DEPARTMENT, Some(DIVISION), "department"),
        ],
        Vec::new(),
    )
    .unwrap()
}

/// A head of `unit`: member there, holding `RELEASE` for it.
fn head(unit: UnitId) -> Actor {
    Actor {
        units: vec![unit],
        grants: vec![Grant {
            scope: unit,
            owner: DIRECTORATE,
            permissions: [RELEASE.to_owned()].into(),
        }],
    }
}

fn period(text: &str) -> Period {
    Period::parse(text).unwrap()
}

#[test]
fn periods_are_years_halves_or_quarters() {
    for (text, label) in [
        ("2027", "2027"),
        ("2027-H1", "1. Halbjahr 2027"),
        ("2027-H2", "2. Halbjahr 2027"),
        ("2027-Q1", "1. Quartal 2027"),
        ("2027-Q4", "4. Quartal 2027"),
    ] {
        let parsed = period(text);
        assert_eq!(
            (parsed.to_string(), parsed.label(), parsed.year()),
            (text.to_owned(), label.to_owned(), 2027)
        );
    }
    assert_eq!(period("2027-Q2").part(), Part::Quarter(2));
    for bad in [
        "",
        "27",
        "02027",
        "2027-",
        "2027-H3",
        "2027-Q0",
        "2027-Q5",
        "2027-q1",
        "1999",
        "2101",
        "abcd",
        "2027-H1-x",
    ] {
        assert_eq!(Period::parse(bad), Err(OkrError::Period), "{bad}");
    }
    assert_eq!(Period::parse("2000").map(Period::year), Ok(2000));
    assert_eq!(Period::parse("2100").map(Period::year), Ok(2100));
}

#[test]
fn a_period_lies_within_its_year_and_half() {
    let inside = [
        ("2027-Q1", "2027"),
        ("2027-Q2", "2027-H1"),
        ("2027-Q3", "2027-H2"),
        ("2027-Q4", "2027-H2"),
        ("2027-H2", "2027"),
        ("2027-H1", "2027-H1"),
        ("2027-Q3", "2027-Q3"),
        ("2027", "2027"),
    ];
    for (small, large) in inside {
        assert!(period(small).within(period(large)), "{small} in {large}");
    }
    let outside = [
        ("2027-Q3", "2027-H1"),
        ("2027-Q2", "2027-H2"),
        ("2027", "2027-H1"),
        ("2027-H1", "2027-Q1"),
        ("2027-Q1", "2027-Q2"),
        ("2027-H1", "2027-H2"),
        ("2028-Q1", "2027"),
    ];
    for (small, large) in outside {
        assert!(!period(small).within(period(large)), "{small} not in {large}");
    }
}

#[test]
fn titles_are_trimmed_and_bounded() {
    assert_eq!(
        title("  Katalog modernisieren "),
        Ok("Katalog modernisieren".to_owned())
    );
    assert_eq!(title(&"x".repeat(200)).map(|text| text.len()), Ok(200));
    for bad in ["", "   ", "a\nb", "a\u{7}b"] {
        assert_eq!(title(bad), Err(OkrError::Title), "{bad:?}");
    }
    assert_eq!(title(&"x".repeat(201)), Err(OkrError::Title));
}

#[test]
fn descriptions_keep_lines_and_are_bounded() {
    assert_eq!(description(" Zeile 1\nZeile\t2 "), Ok("Zeile 1\nZeile\t2".to_owned()));
    assert_eq!(description(""), Ok(String::new()));
    assert_eq!(
        description(&"ä".repeat(4000)).map(|text| text.chars().count()),
        Ok(4000)
    );
    assert_eq!(description(&"x".repeat(4001)), Err(OkrError::Description));
    assert_eq!(description("a\u{1b}b"), Err(OkrError::Description));
}

// req: STR-01.1
#[test]
fn a_key_result_measures_from_its_baseline_to_its_target() {
    assert_eq!(values(0.0, 10.0), Ok(()));
    assert_eq!(values(80.0, 20.0), Ok(()));
    assert_eq!(values(5.0, 5.0), Err(OkrError::SameValues));
    // The smallest span that counts as a span at all.
    assert_eq!(values(0.0, f64::EPSILON), Ok(()));
    assert_eq!(values(f64::NAN, 1.0), Err(OkrError::Value));
    assert_eq!(values(1.0, f64::INFINITY), Err(OkrError::Value));
    // Upwards, downwards, before the first check-in, beyond either end.
    let cases = [
        (0.0, 10.0, None, 0),
        (0.0, 10.0, Some(2.5), 25),
        (0.0, 10.0, Some(10.0), 100),
        (0.0, 10.0, Some(12.0), 100),
        (0.0, 10.0, Some(-3.0), 0),
        (80.0, 20.0, Some(50.0), 50),
        (80.0, 20.0, Some(20.0), 100),
        (80.0, 20.0, Some(90.0), 0),
        (0.0, 3.0, Some(1.0), 33),
        (0.0, 3.0, Some(2.0), 67),
        (1.0, 1.0, Some(1.0), 0),
        (1.0, 1.0, Some(3.0), 0),
        (0.0, f64::EPSILON, Some(f64::EPSILON), 100),
        (0.0, 10.0, Some(f64::NAN), 0),
    ];
    for (baseline, target, current, percent) in cases {
        assert_eq!(
            progress(baseline, target, current),
            percent,
            "{baseline} {target} {current:?}"
        );
    }
}

#[test]
fn values_are_kept_in_thousandths() {
    assert_eq!(milli(1.5), Ok(1500));
    assert_eq!(milli(-0.0004), Ok(0));
    assert_eq!(milli(0.0005), Ok(1));
    assert_eq!(milli(MAX_VALUE), Ok(1_000_000_000_000_000));
    assert_eq!(milli(-MAX_VALUE), Ok(-1_000_000_000_000_000));
    for bad in [MAX_VALUE * 1.01, f64::NAN, f64::NEG_INFINITY] {
        assert_eq!(milli(bad), Err(OkrError::Value), "{bad}");
    }
    assert!((from_milli(1500) - 1.5).abs() < f64::EPSILON);
    assert!((from_milli(-250) + 0.25).abs() < f64::EPSILON);
}

#[test]
fn limits_leave_room_until_they_are_reached() {
    assert_eq!(room(0, MAX_OBJECTIVES), Ok(()));
    assert_eq!(room(MAX_OBJECTIVES - 1, MAX_OBJECTIVES), Ok(()));
    assert_eq!(
        room(MAX_OBJECTIVES, MAX_OBJECTIVES),
        Err(OkrError::TooMany(MAX_OBJECTIVES))
    );
    assert_eq!(OkrError::TooMany(8).to_string(), "Höchstens 8 Einträge.");
}

// req: STR-03.1, STR-05.1
#[test]
fn an_objective_contributes_only_to_one_above_in_a_containing_period() {
    let tree = tree();
    let year = period("2027");
    // Department to division, division to the strategy, a quarter to its year.
    assert_eq!(may_contribute(&tree, DEPARTMENT, year, DIVISION, year), Ok(()));
    assert_eq!(may_contribute(&tree, DIVISION, year, DIRECTORATE, year), Ok(()));
    assert_eq!(
        may_contribute(&tree, TEAM, period("2027-Q2"), DIRECTORATE, period("2027-H1")),
        Ok(())
    );
    // A staff unit contributes to the strategy, or keeps objectives of its own.
    assert_eq!(may_contribute(&tree, STAFF, year, DIRECTORATE, year), Ok(()));
    let refused = [
        (DEPARTMENT, year, DEPARTMENT, year),
        (DIVISION, year, DEPARTMENT, year),
        (DEPARTMENT, year, OTHER_DEPARTMENT, year),
        (DEPARTMENT, year, STAFF, year),
        (DEPARTMENT, year, DIVISION, period("2027-H1")),
        (DEPARTMENT, period("2028"), DIVISION, year),
    ];
    for (unit, own, target, target_period) in refused {
        assert_eq!(
            may_contribute(&tree, unit, own, target, target_period),
            Err(OkrError::Contribution),
            "{unit} to {target}"
        );
    }
}

// req: STR-06.1
#[test]
fn the_unit_directly_above_releases_and_never_its_writer() {
    let tree = tree();
    assert_eq!(approver_unit(&tree, DEPARTMENT), Some(DIVISION));
    assert_eq!(approver_unit(&tree, STAFF), Some(DIRECTORATE));
    assert_eq!(approver_unit(&tree, DIRECTORATE), None);
    assert_eq!(approver_unit(&tree, 99), None);
}

// req: STR-06.1
#[test]
fn only_a_key_holder_above_who_wrote_nothing_releases() {
    let tree = tree();
    let none = BTreeSet::new();
    // The division releases its department's OKR.
    assert_eq!(
        check_release(&tree, &head(DIVISION), RELEASE, DEPARTMENT, 7, &none),
        Ok(())
    );
    // The directorate holds the key above the division too.
    assert_eq!(
        check_release(&tree, &head(DIRECTORATE), RELEASE, DEPARTMENT, 7, &none),
        Ok(())
    );
    // The department's own head does not, nor a sibling department's.
    assert_eq!(
        check_release(&tree, &head(DEPARTMENT), RELEASE, DEPARTMENT, 7, &none),
        Err(OkrError::NotAbove)
    );
    assert_eq!(
        check_release(&tree, &head(OTHER_DEPARTMENT), RELEASE, DEPARTMENT, 7, &none),
        Err(OkrError::NotAbove)
    );
    // Without the key, or as a writer of the set.
    let mut keyless = head(DIVISION);
    keyless.grants[0].permissions.clear();
    assert_eq!(
        check_release(&tree, &keyless, RELEASE, DEPARTMENT, 7, &none),
        Err(OkrError::NotAbove)
    );
    assert_eq!(
        check_release(&tree, &head(DIVISION), RELEASE, DEPARTMENT, 7, &[7].into()),
        Err(OkrError::Writer)
    );
    // The strategy itself has no release.
    assert_eq!(
        check_release(&tree, &head(DIRECTORATE), RELEASE, DIRECTORATE, 7, &none),
        Err(OkrError::NoRelease)
    );
}
