use std::collections::BTreeSet;

use ulb_core::org::{Kind, OrgTree, Unit, UnitId};

use super::*;

const ROOT: UnitId = 1;
const DEPARTMENT: UnitId = 2;
const TEAM_A: UnitId = 3;
const TEAM_B: UnitId = 4;
const INSTITUTE: UnitId = 5;

const HEAD: u64 = 10;
const REVIEW: u64 = 11;

fn tree() -> OrgTree {
    let kind = |key: &str, isolated| Kind {
        key: key.into(),
        label: key.into(),
        isolated,
        owns_services: false,
    };
    let unit = |id, parent, kind: &str| Unit {
        id,
        parent,
        kind: kind.into(),
    };
    OrgTree::new(
        vec![
            kind("directorate", false),
            kind("department", false),
            kind("team", false),
            kind("institute", true),
        ],
        vec![
            unit(ROOT, None, "directorate"),
            unit(DEPARTMENT, Some(ROOT), "department"),
            unit(TEAM_A, Some(DEPARTMENT), "team"),
            unit(TEAM_B, Some(DEPARTMENT), "team"),
            unit(INSTITUTE, Some(ROOT), "institute"),
        ],
        Vec::new(),
    )
    .unwrap()
}

fn rule(id: u64, role_id: u64, artifact_type: Option<&str>, space_id: Option<u64>) -> Rule {
    Rule {
        id,
        role_id,
        artifact_type: artifact_type.map(str::to_owned),
        space_id,
        part: Part::Approve,
    }
}

fn ids(rules: &[&Rule]) -> Vec<u64> {
    rules.iter().map(|rule| rule.id).collect()
}

fn set(values: &[u64]) -> BTreeSet<u64> {
    values.iter().copied().collect()
}

// req: ANF-05.1
#[test]
fn a_rule_binds_a_role_to_a_type_a_space_or_both() {
    assert_eq!(check_rule(Some("TK"), None, &["TK"], 0), Ok(()));
    assert_eq!(check_rule(None, Some(7), &["TK"], 0), Ok(()));
    assert_eq!(check_rule(Some("TK"), Some(7), &["TK"], 0), Ok(()));
    assert_eq!(check_rule(None, None, &["TK"], 0), Err(RuleError::NoTarget));
}

#[test]
fn a_rule_names_only_a_type_that_names_its_writers() {
    assert_eq!(
        check_rule(Some("ORG"), None, &["TK"], 0),
        Err(RuleError::UnknownType("ORG".into()))
    );
    let long = "T".repeat(17);
    assert_eq!(
        check_rule(Some(&long), None, &[long.as_str()], 0),
        Err(RuleError::UnknownType(long.clone()))
    );
    assert_eq!(check_rule(Some(&long[..16]), None, &[&long[..16]], 0), Ok(()));
}

#[test]
fn the_rules_are_limited() {
    assert_eq!(check_rule(Some("TK"), None, &["TK"], MAX_RULES - 1), Ok(()));
    assert_eq!(
        check_rule(Some("TK"), None, &["TK"], MAX_RULES),
        Err(RuleError::TooMany)
    );
}

#[test]
fn a_rule_applies_when_every_target_it_names_matches() {
    let by_type = rule(1, HEAD, Some("TK"), None);
    let by_space = rule(2, HEAD, None, Some(7));
    let by_both = rule(3, HEAD, Some("TK"), Some(7));
    for (prefix, space, expected) in [
        ("TK", Some(7), [true, true, true]),
        ("TK", Some(8), [true, false, false]),
        ("TK", None, [true, false, false]),
        ("WI", Some(7), [false, true, false]),
        ("WI", None, [false, false, false]),
    ] {
        let got = [&by_type, &by_space, &by_both].map(|rule| applies(rule, prefix, space));
        assert_eq!(got, expected, "{prefix} in {space:?}");
    }
    let rules = [by_type, by_space, by_both];
    assert_eq!(ids(&applicable(&rules, "TK", Some(7))), [1, 2, 3]);
    assert_eq!(ids(&applicable(&rules, "WI", Some(7))), [2]);
}

#[test]
fn a_document_is_approved_when_every_applicable_rule_has_an_approval() {
    let rules = [rule(1, HEAD, Some("TK"), None), rule(2, REVIEW, None, Some(7))];
    let both = applicable(&rules, "TK", Some(7));
    assert!(!approved(&both, &set(&[])));
    assert!(!approved(&both, &set(&[1])));
    assert_eq!(ids(&pending(&both, &set(&[1]))), [2]);
    assert!(approved(&both, &set(&[1, 2])));
    // An approval of a rule that does not apply counts for nothing.
    assert!(!approved(&both, &set(&[1, 9])));
}

#[test]
fn a_document_no_rule_applies_to_is_never_approved() {
    assert!(!approved(&[], &set(&[])));
    assert!(!approved(&[], &set(&[1])));
}

#[test]
fn whoever_wrote_a_document_cannot_approve_it() {
    let rules = [rule(1, HEAD, Some("TK"), None)];
    let open = applicable(&rules, "TK", None);
    assert_eq!(approve(&open, &set(&[]), &set(&[HEAD]), true), Err(Refusal::Writer));
    assert_eq!(Refusal::Writer.status(), 403);
    // Also when nothing is left to approve: a writer learns no more.
    assert_eq!(approve(&open, &set(&[1]), &set(&[HEAD]), true), Err(Refusal::Writer));
}

#[test]
fn only_a_holder_of_an_applicable_role_approves() {
    let rules = [rule(1, HEAD, Some("TK"), None), rule(2, REVIEW, None, Some(7))];
    let both = applicable(&rules, "TK", Some(7));
    assert_eq!(approve(&both, &set(&[]), &set(&[99]), false), Err(Refusal::NoRole));
    assert_eq!(Refusal::NoRole.status(), 403);
    assert_eq!(ids(&approve(&both, &set(&[]), &set(&[HEAD]), false).unwrap()), [1]);
    assert_eq!(
        ids(&approve(&both, &set(&[]), &set(&[HEAD, REVIEW]), false).unwrap()),
        [1, 2]
    );
    assert_eq!(
        ids(&approve(&both, &set(&[1]), &set(&[HEAD, REVIEW]), false).unwrap()),
        [2]
    );
    // A role of a rule that does not apply here approves nothing.
    let other = applicable(&rules, "WI", None);
    assert_eq!(approve(&other, &set(&[]), &set(&[HEAD]), false), Err(Refusal::NoRule));
}

#[test]
fn an_approval_is_given_once() {
    let rules = [rule(1, HEAD, Some("TK"), None), rule(2, REVIEW, Some("TK"), None)];
    let both = applicable(&rules, "TK", None);
    assert_eq!(approve(&both, &set(&[1]), &set(&[HEAD]), false), Err(Refusal::Done));
    assert_eq!(Refusal::Done.status(), 409);
    assert_eq!(Refusal::NoRule.status(), 422);
}

// req: ANF-04.1
#[test]
fn a_role_holds_where_a_permission_of_it_would_hold() {
    let tree = tree();
    let grant = |role_id, scope, owner| RoleGrant { role_id, scope, owner };
    // Assigned for the department: holds on its teams, not on the root.
    let grants = [grant(HEAD, DEPARTMENT, ROOT)];
    assert_eq!(roles_held(&tree, &[DEPARTMENT], &grants, TEAM_A), set(&[HEAD]));
    assert_eq!(roles_held(&tree, &[DEPARTMENT], &grants, TEAM_B), set(&[HEAD]));
    assert_eq!(roles_held(&tree, &[DEPARTMENT], &grants, ROOT), set(&[]));
    // A team member with a team grant does not hold it on the sibling team.
    let team = [grant(REVIEW, TEAM_A, DEPARTMENT)];
    assert_eq!(roles_held(&tree, &[TEAM_A], &team, TEAM_A), set(&[REVIEW]));
    assert_eq!(roles_held(&tree, &[TEAM_A], &team, TEAM_B), set(&[]));
    // A role used outside its owner's subtree takes no effect.
    let outside = [grant(REVIEW, TEAM_A, TEAM_B)];
    assert_eq!(roles_held(&tree, &[TEAM_A], &outside, TEAM_A), set(&[]));
    // The scope must be reached as a member: an institute's member never
    // approves in the library, whatever the grant says.
    let foreign = [grant(HEAD, DEPARTMENT, ROOT)];
    assert_eq!(roles_held(&tree, &[INSTITUTE], &foreign, TEAM_A), set(&[]));
    // Without a unit, nothing is seen, nothing held.
    assert_eq!(roles_held(&tree, &[], &grants, TEAM_A), set(&[]));
}

/// Only the approving part gates a document; the others are shown beside
/// it (RACI/DACI, #45).
#[test]
fn only_the_approving_part_gates_a_document() {
    let mut rules = Vec::new();
    for (id, part) in [(1, Part::Do), (2, Part::Approve), (3, Part::Consult), (4, Part::Inform)] {
        rules.push(Rule {
            part,
            ..rule(id, HEAD, Some("TK"), None)
        });
    }
    assert_eq!(ids(&involved(&rules, "TK", None)), [1, 2, 3, 4]);
    assert_eq!(ids(&applicable(&rules, "TK", None)), [2]);
    assert!(approved(&applicable(&rules, "TK", None), &set(&[2])));
    let watchers: Vec<Rule> = rules
        .iter()
        .filter(|rule| rule.part != Part::Approve)
        .cloned()
        .collect();
    // A document with only watchers is not approved and cannot be.
    assert!(!approved(&applicable(&watchers, "TK", None), &set(&[1, 3, 4])));
    assert_eq!(
        approve(&applicable(&watchers, "TK", None), &set(&[]), &set(&[HEAD]), false),
        Err(Refusal::NoRule)
    );
}

#[test]
fn raci_and_daci_name_the_same_four_parts() {
    let letters = |method: Method| Part::ALL.map(|part| method.letter(part));
    assert_eq!(letters(Method::Raci), ['R', 'A', 'C', 'I']);
    assert_eq!(letters(Method::Daci), ['D', 'A', 'C', 'I']);
    for method in Method::ALL {
        assert_eq!(Method::parse(method.key()), Some(method));
    }
    for part in Part::ALL {
        assert_eq!(Part::parse(part.key()), Some(part));
    }
    assert_eq!(Method::parse("rasci"), None);
    assert_eq!(Part::parse("Approve"), None);
}
