use super::*;

const ROOT: UnitId = 1;
const DIVISION: UnitId = 2;
const DEPARTMENT: UnitId = 3;
const TEAM_A: UnitId = 4;
const TEAM_B: UnitId = 5;
const STAFF: UnitId = 6;
const INSTITUTE_1: UnitId = 7;
const INSTITUTE_1_TEAM: UnitId = 8;
const INSTITUTE_2: UnitId = 9;
const INSTITUTE_2_TEAM: UnitId = 10;

fn kind(key: &str, isolated: bool, owns_services: bool) -> Kind {
    Kind {
        key: key.into(),
        label: key.into(),
        isolated,
        owns_services,
    }
}

fn kinds() -> Vec<Kind> {
    vec![
        kind("directorate", false, false),
        kind("division", false, false),
        kind("staff-unit", false, false),
        kind("department", false, false),
        kind("team", false, true),
        kind("institute", true, false),
    ]
}

fn unit(id: UnitId, parent: Option<UnitId>, kind: &str) -> Unit {
    Unit {
        id,
        parent,
        kind: kind.into(),
    }
}

/// A two-tier organisation: a central part with divisions, departments,
/// teams and a staff unit, and two institutes with a team each.
fn units() -> Vec<Unit> {
    vec![
        unit(ROOT, None, "directorate"),
        unit(DIVISION, Some(ROOT), "division"),
        unit(DEPARTMENT, Some(DIVISION), "department"),
        unit(TEAM_A, Some(DEPARTMENT), "team"),
        unit(TEAM_B, Some(DEPARTMENT), "team"),
        unit(STAFF, Some(ROOT), "staff-unit"),
        unit(INSTITUTE_1, Some(ROOT), "institute"),
        unit(INSTITUTE_1_TEAM, Some(INSTITUTE_1), "team"),
        unit(INSTITUTE_2, Some(ROOT), "institute"),
        unit(INSTITUTE_2_TEAM, Some(INSTITUTE_2), "team"),
    ]
}

fn tree(shares: Vec<Share>) -> OrgTree {
    OrgTree::new(kinds(), units(), shares).unwrap()
}

// Tree shape --------------------------------------------------------------

#[test]
fn an_empty_organisation_is_valid_and_has_no_root() {
    let tree = OrgTree::new(kinds(), vec![], vec![]).unwrap();
    assert_eq!(tree.root(), None);
    assert!(!tree.contains(ROOT));
}

#[test]
fn the_two_tier_organisation_has_one_root() {
    let tree = tree(vec![]);
    assert_eq!(tree.root(), Some(ROOT));
    assert_eq!(tree.path_to_root(TEAM_A), vec![TEAM_A, DEPARTMENT, DIVISION, ROOT]);
    assert_eq!(tree.path_to_root(ROOT), vec![ROOT]);
    assert_eq!(tree.path_to_root(99), Vec::<UnitId>::new());
}

// req: STR-02.1
#[test]
fn levels_are_data_so_any_names_work() {
    let kinds = vec![
        kind("company", false, false),
        kind("business-unit", true, false),
        kind("squad", false, true),
    ];
    let units = vec![
        unit(1, None, "company"),
        unit(2, Some(1), "business-unit"),
        unit(3, Some(2), "squad"),
    ];
    let tree = OrgTree::new(kinds, units, vec![]).unwrap();
    assert_eq!(tree.domain(3), Some(2));
    assert!(tree.check_service_owner(3).is_ok());
}

#[test]
fn rejects_invalid_and_duplicate_kinds() {
    assert_eq!(
        OrgTree::new(vec![kind("Team", false, false)], vec![], vec![]).unwrap_err(),
        OrgError::InvalidKindKey("Team".into())
    );
    assert_eq!(
        OrgTree::new(vec![kind("abc", false, false)], vec![], vec![]).unwrap_err(),
        OrgError::InvalidKindKey("abc".into())
    );
    let twice = vec![kind("team", false, false), kind("team", true, false)];
    assert_eq!(
        OrgTree::new(twice, vec![], vec![]).unwrap_err(),
        OrgError::DuplicateKind("team".into())
    );
}

#[test]
fn kind_keys_follow_the_bundle_key_rule() {
    assert!(kind_key_is_valid("team"));
    assert!(kind_key_is_valid("staff-unit-2"));
    assert!(kind_key_is_valid(&"a".repeat(32)));
    assert!(!kind_key_is_valid(&"a".repeat(33)));
    assert!(!kind_key_is_valid("tea"));
    assert!(!kind_key_is_valid("te am"));
    assert!(!kind_key_is_valid("team_a"));
}

#[test]
fn rejects_duplicate_units_and_unknown_kinds() {
    let mut twice = units();
    twice.push(unit(TEAM_A, Some(ROOT), "team"));
    assert_eq!(
        OrgTree::new(kinds(), twice, vec![]).unwrap_err(),
        OrgError::DuplicateUnit(TEAM_A)
    );

    let unknown = vec![unit(ROOT, None, "galaxy")];
    assert_eq!(
        OrgTree::new(kinds(), unknown, vec![]).unwrap_err(),
        OrgError::UnknownKind {
            unit: ROOT,
            kind: "galaxy".into()
        }
    );
}

#[test]
fn rejects_unknown_parents_and_share_units() {
    let orphan = vec![unit(ROOT, None, "directorate"), unit(2, Some(42), "team")];
    assert_eq!(
        OrgTree::new(kinds(), orphan, vec![]).unwrap_err(),
        OrgError::UnknownUnit(42)
    );

    let bad_from = vec![Share { from: 42, to: ROOT }];
    assert_eq!(
        OrgTree::new(kinds(), units(), bad_from).unwrap_err(),
        OrgError::UnknownUnit(42)
    );
    let bad_to = vec![Share { from: ROOT, to: 43 }];
    assert_eq!(
        OrgTree::new(kinds(), units(), bad_to).unwrap_err(),
        OrgError::UnknownUnit(43)
    );
}

#[test]
fn rejects_several_roots_and_no_root() {
    let two = vec![unit(1, None, "directorate"), unit(2, None, "directorate")];
    assert_eq!(
        OrgTree::new(kinds(), two, vec![]).unwrap_err(),
        OrgError::SeveralRoots(vec![1, 2])
    );

    let ring = vec![unit(1, Some(2), "team"), unit(2, Some(1), "team")];
    assert_eq!(OrgTree::new(kinds(), ring, vec![]).unwrap_err(), OrgError::NoRoot);
}

#[test]
fn rejects_a_cycle_beside_the_root() {
    let units = vec![
        unit(1, None, "directorate"),
        unit(2, Some(3), "team"),
        unit(3, Some(2), "team"),
    ];
    assert_eq!(
        OrgTree::new(kinds(), units, vec![]).unwrap_err(),
        OrgError::Cycle(vec![2, 3])
    );
}

// Domains and visibility (Q12) ----------------------------------------------

#[test]
fn the_domain_is_the_nearest_institute_or_the_root() {
    let tree = tree(vec![]);
    assert_eq!(tree.domain(TEAM_A), Some(ROOT));
    assert_eq!(tree.domain(ROOT), Some(ROOT));
    assert_eq!(tree.domain(INSTITUTE_1), Some(INSTITUTE_1));
    assert_eq!(tree.domain(INSTITUTE_1_TEAM), Some(INSTITUTE_1));
    assert_eq!(tree.domain(99), None);
}

#[test]
fn a_higher_unit_sees_everything_below_it() {
    let tree = tree(vec![]);
    for owner in [
        ROOT,
        DIVISION,
        TEAM_A,
        STAFF,
        INSTITUTE_1,
        INSTITUTE_1_TEAM,
        INSTITUTE_2_TEAM,
    ] {
        assert!(tree.can_see(&[ROOT], owner), "root sees {owner}");
    }
    assert!(tree.can_see(&[INSTITUTE_1], INSTITUTE_1_TEAM));
}

#[test]
fn central_units_see_the_central_domain_but_no_institute() {
    let tree = tree(vec![]);
    assert!(tree.can_see(&[TEAM_A], TEAM_B));
    assert!(tree.can_see(&[TEAM_A], STAFF));
    assert!(tree.can_see(&[TEAM_A], ROOT));
    assert!(!tree.can_see(&[TEAM_A], INSTITUTE_1));
    assert!(!tree.can_see(&[DIVISION], INSTITUTE_1_TEAM));
}

#[test]
fn an_institute_sees_only_its_own_data() {
    let tree = tree(vec![]);
    assert!(tree.can_see(&[INSTITUTE_1_TEAM], INSTITUTE_1));
    assert!(tree.can_see(&[INSTITUTE_1_TEAM], INSTITUTE_1_TEAM));
    for foreign in [ROOT, DIVISION, TEAM_A, STAFF, INSTITUTE_2, INSTITUTE_2_TEAM] {
        assert!(
            !tree.can_see(&[INSTITUTE_1], foreign),
            "institute 1 must not see {foreign}"
        );
        assert!(
            !tree.can_see(&[INSTITUTE_1_TEAM], foreign),
            "institute 1 team must not see {foreign}"
        );
    }
}

#[test]
fn a_share_releases_a_subtree_to_a_subtree() {
    let tree = tree(vec![Share {
        from: INSTITUTE_2,
        to: INSTITUTE_1,
    }]);
    assert!(tree.can_see(&[INSTITUTE_1], INSTITUTE_2));
    assert!(tree.can_see(&[INSTITUTE_1_TEAM], INSTITUTE_2_TEAM));
    // One direction only, and nothing outside the released subtree.
    assert!(!tree.can_see(&[INSTITUTE_2], INSTITUTE_1));
    assert!(!tree.can_see(&[INSTITUTE_1], TEAM_A));
}

#[test]
fn central_data_can_be_released_to_an_institute() {
    let tree = tree(vec![Share {
        from: DEPARTMENT,
        to: INSTITUTE_1_TEAM,
    }]);
    assert!(tree.can_see(&[INSTITUTE_1_TEAM], TEAM_A));
    assert!(
        !tree.can_see(&[INSTITUTE_1], TEAM_A),
        "the share goes to the team, not the whole institute"
    );
    assert!(!tree.can_see(&[INSTITUTE_1_TEAM], STAFF));
}

#[test]
fn nobody_sees_without_a_unit_and_nobody_sees_unknown_units() {
    let tree = tree(vec![]);
    assert!(!tree.can_see(&[], TEAM_A));
    assert!(!tree.can_see(&[99], TEAM_A));
    assert!(!tree.can_see(&[ROOT], 99));
}

#[test]
fn several_memberships_add_up() {
    let tree = tree(vec![]);
    assert!(tree.can_see(&[INSTITUTE_1_TEAM, TEAM_A], TEAM_B));
    assert!(tree.can_see(&[INSTITUTE_1_TEAM, TEAM_A], INSTITUTE_1));
    assert!(!tree.can_see(&[INSTITUTE_1_TEAM, TEAM_A], INSTITUTE_2));
}

// Editing ----------------------------------------------------------------

// req: ORG-01.2
#[test]
fn central_and_decentral_editing() {
    let tree = tree(vec![]);
    assert!(
        tree.can_manage(&[ROOT], INSTITUTE_1_TEAM),
        "central editing from the top"
    );
    assert!(
        tree.can_manage(&[INSTITUTE_1], INSTITUTE_1_TEAM),
        "decentral editing inside the institute"
    );
    assert!(tree.can_manage(&[INSTITUTE_1], INSTITUTE_1));
    assert!(!tree.can_manage(&[INSTITUTE_1], INSTITUTE_2_TEAM));
    assert!(
        !tree.can_manage(&[INSTITUTE_1_TEAM], INSTITUTE_1),
        "a team cannot edit its parent"
    );
    assert!(!tree.can_manage(&[TEAM_A], TEAM_B), "seeing is not editing");
    assert!(!tree.can_manage(&[ROOT], 99));
}

#[test]
fn moves_keep_the_tree_a_tree() {
    let tree = tree(vec![]);
    assert_eq!(tree.check_move(TEAM_A, STAFF), Ok(()));
    assert_eq!(tree.check_move(ROOT, STAFF), Err(OrgError::RootIsFixed));
    assert_eq!(
        tree.check_move(DIVISION, TEAM_A),
        Err(OrgError::MoveIntoOwnSubtree {
            unit: DIVISION,
            parent: TEAM_A
        })
    );
    assert_eq!(
        tree.check_move(DIVISION, DIVISION),
        Err(OrgError::MoveIntoOwnSubtree {
            unit: DIVISION,
            parent: DIVISION
        })
    );
    assert_eq!(tree.check_move(99, ROOT), Err(OrgError::UnknownUnit(99)));
    assert_eq!(tree.check_move(TEAM_A, 99), Err(OrgError::UnknownUnit(99)));
}

// req: GRD-11.1
#[test]
fn only_units_of_a_service_owning_kind_own_a_service() {
    let tree = tree(vec![]);
    assert_eq!(tree.check_service_owner(TEAM_A), Ok(()));
    assert_eq!(tree.check_service_owner(INSTITUTE_1_TEAM), Ok(()));
    assert_eq!(
        tree.check_service_owner(DEPARTMENT),
        Err(OrgError::CannotOwnServices {
            unit: DEPARTMENT,
            kind: "department".into()
        })
    );
    assert_eq!(tree.check_service_owner(99), Err(OrgError::UnknownUnit(99)));
}

#[test]
fn kind_of_reads_the_flags() {
    let tree = tree(vec![]);
    assert!(tree.kind_of(INSTITUTE_1).unwrap().isolated);
    assert!(!tree.kind_of(TEAM_A).unwrap().isolated);
    assert_eq!(tree.kind_of(99), None);
}
