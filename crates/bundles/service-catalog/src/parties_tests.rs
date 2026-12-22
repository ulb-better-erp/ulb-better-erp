use super::{MAX_EXPERTS, Naming, Role, Segment, check};
use crate::phase::Phase;

fn naming() -> Naming {
    Naming {
        product_owner: Some(1),
        project_lead: Some(2),
        experts: vec![(1, vec![3, 4]), (4, vec![3])],
    }
}

#[test]
fn a_full_naming_gives_every_party_in_order() {
    assert_eq!(
        check(&naming(), |_| true).unwrap(),
        [
            (1, Role::ProductOwner),
            (2, Role::ProjectLead),
            (3, Role::Expert(1)),
            (4, Role::Expert(1)),
            (3, Role::Expert(4)),
        ]
    );
}

#[test]
fn a_draft_needs_its_product_owner() {
    let without = Naming {
        product_owner: None,
        ..naming()
    };
    assert_eq!(
        check(&without, |_| true).unwrap_err(),
        ["product_owner: a draft needs its product owner"]
    );
}

#[test]
fn every_problem_is_named_with_its_field() {
    let bad = Naming {
        product_owner: Some(9),
        project_lead: None,
        experts: vec![
            (0, vec![1]),
            (5, vec![1]),
            (2, vec![1, 1]),
            (2, vec![]),
            (3, (0..=MAX_EXPERTS as u64).collect()),
        ],
    };
    assert_eq!(
        check(&bad, |id| id != 9).unwrap_err(),
        [
            "experts: decision point 0 is not 1 to 4",
            "experts: decision point 5 is not 1 to 4",
            "experts: account 1 is named twice for decision point 2",
            "experts: decision point 2 is named twice",
            "experts: at most 12 for decision point 3",
            "product_owner: account 9 is no person you can name",
            "experts: account 9 is no person you can name",
        ]
    );
}

#[test]
fn exactly_the_most_experts_pass() {
    let full = Naming {
        experts: vec![(2, (1..=MAX_EXPERTS as u64).collect())],
        ..naming()
    };
    assert!(check(&full, |_| true).is_ok());
}

#[test]
fn roles_read_back_as_stored() {
    for role in [Role::ProductOwner, Role::ProjectLead, Role::Expert(1), Role::Expert(4)] {
        assert_eq!(Role::parse(role.key(), role.point()), Some(role));
    }
    for (key, point) in [
        ("expert", None),
        ("expert", Some(0)),
        ("expert", Some(5)),
        ("product_owner", Some(1)),
        ("x", None),
    ] {
        assert_eq!(Role::parse(key, point), None, "{key} {point:?}");
    }
    assert_eq!(Role::Expert(2).label(), "Expertengruppe Entscheidungspunkt 2");
    assert_eq!(Role::ProjectLead.label(), "Projektleitung");
    assert_eq!(Role::ProductOwner.label(), "Product Owner");
}

#[test]
fn the_phases_fall_into_the_handbooks_three_groups() {
    let groups: Vec<Segment> = Phase::ALL.into_iter().map(Segment::of).collect();
    assert_eq!(
        groups,
        [
            Segment::Creation,
            Segment::Engineering,
            Segment::Engineering,
            Segment::Management,
            Segment::Management,
        ]
    );
    assert_eq!(Segment::Creation.label(), "Service Creation");
    assert_eq!(Segment::Engineering.label(), "Service Engineering");
    assert_eq!(Segment::Management.label(), "Service Management");
}
