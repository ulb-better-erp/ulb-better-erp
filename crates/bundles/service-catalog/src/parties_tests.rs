use super::{MAX_EXPERTS, Naming, Role, Segment, check, similar};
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
    for role in [
        Role::ProductOwner,
        Role::ProjectLead,
        Role::Expert(1),
        Role::Expert(4),
        Role::Stakeholder,
    ] {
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

#[test]
fn a_similar_name_shares_a_word_or_holds_the_other() {
    let candidates: Vec<(u64, String)> = [
        (1, "Fernleihe"),
        (2, "Digitalisierung auf Abruf"),
        (3, "Discovery-Suche"),
        (4, "Scan"),
        (5, "   "),
    ]
    .into_iter()
    .map(|(id, name)| (id, name.to_owned()))
    .collect();
    let ids = |name: &str| similar(name, &candidates).into_iter().copied().collect::<Vec<u64>>();
    assert_eq!(ids("Fernleihe für Studierende"), [1]);
    assert_eq!(ids("digitalisierung"), [2], "case does not count");
    assert_eq!(ids("Suche"), [3], "a word of a hyphenated name");
    assert_eq!(ids("Scan-Service"), [4], "the other name is held in it");
    assert_eq!(ids("Fern"), [1], "it is held in the other name");
    assert_eq!(ids("Auf Abruf"), [2], "a shorter word alone does not count, Abruf does");
    assert_eq!(ids("Kaffee"), Vec::<u64>::new());
    assert_eq!(ids("  "), Vec::<u64>::new(), "an empty name is like nothing");
    assert_eq!(ids("auf"), [2], "held in the other name");
}

#[test]
fn a_stakeholder_has_no_decision_point() {
    assert_eq!(Role::Stakeholder.label(), "Stakeholder");
    assert_eq!(Role::Stakeholder.field(), "stakeholder");
    assert_eq!(Role::parse("stakeholder", Some(1)), None);
}

#[test]
fn a_shared_word_counts_where_neither_name_holds_the_other() {
    let candidates = vec![
        (1_u64, "Fernleihe".to_owned()),
        (2, "Digitalisierung auf Abruf".to_owned()),
    ];
    let ids = |name: &str| similar(name, &candidates).into_iter().copied().collect::<Vec<u64>>();
    assert_eq!(ids("Karten-Digitalisierung"), [2]);
    assert_eq!(ids("Fernleihe, Kurier"), [1]);
}
