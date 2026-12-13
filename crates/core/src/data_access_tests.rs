use std::collections::BTreeSet;

use super::*;
use crate::class::InformationClass::{V1, V2, V3, V4};
use crate::org::roles::Grant;
use crate::org::{Kind, Unit};

const ROOT: UnitId = 1;
const DIVISION: UnitId = 2;
const DEPARTMENT: UnitId = 3;
const TEAM_A: UnitId = 4;
const TEAM_B: UnitId = 5;
const UNITS: [UnitId; 5] = [ROOT, DIVISION, DEPARTMENT, TEAM_A, TEAM_B];
const ZONES: [Zone; 2] = [Zone::N, Zone::V3];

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
        vec![kind("directorate"), kind("division"), kind("department"), kind("team")],
        vec![
            unit(ROOT, None, "directorate"),
            unit(DIVISION, Some(ROOT), "division"),
            unit(DEPARTMENT, Some(DIVISION), "department"),
            unit(TEAM_A, Some(DEPARTMENT), "team"),
            unit(TEAM_B, Some(DEPARTMENT), "team"),
        ],
        vec![],
    )
    .unwrap()
}

fn grant(scope: UnitId, keys: &[&str]) -> Grant {
    Grant {
        scope,
        owner: ROOT,
        permissions: keys.iter().map(|key| (*key).to_owned()).collect::<BTreeSet<_>>(),
    }
}

fn actor(unit: UnitId, grants: Vec<Grant>) -> Actor {
    Actor {
        units: vec![unit],
        grants,
    }
}

const KEY_SETS: [&[&str]; 4] = [&[], &[READ_V2], &[READ_V3], &[READ_V2, READ_V3]];

/// Every actor with one unit and up to two grants of read keys, on any
/// unit: 5 * (1 + 20 + 20 * 20) actors, a deterministic enumeration.
fn actors() -> Vec<Actor> {
    let grants: Vec<Grant> = UNITS
        .iter()
        .flat_map(|&scope| KEY_SETS.iter().map(move |keys| grant(scope, keys)))
        .collect();
    let mut all = Vec::new();
    for &unit in &UNITS {
        all.push(actor(unit, vec![]));
        for first in &grants {
            all.push(actor(unit, vec![first.clone()]));
            for second in &grants {
                all.push(actor(unit, vec![first.clone(), second.clone()]));
            }
        }
    }
    all
}

#[test]
fn read_keys_exist_for_v2_and_v3_only() {
    assert_eq!(read_key(V1), None);
    assert_eq!(read_key(V2), Some(READ_V2));
    assert_eq!(read_key(V3), Some(READ_V3));
    assert_eq!(read_key(V4), None);
    for key in [READ_V2, READ_V3, CONNECTIONS_CLEAR] {
        assert!(crate::org::roles::permission_key_is_valid(key), "{key}");
    }
}

#[test]
fn a_dataset_has_the_class_of_its_highest_source_and_needs_one() {
    assert_eq!(dataset_class(&[]), Err(DataAccessError::NoSource));
    for a in InformationClass::ALL {
        for b in InformationClass::ALL {
            let sources = [
                Source {
                    class: a,
                    owner: TEAM_A,
                },
                Source {
                    class: b,
                    owner: TEAM_B,
                },
            ];
            assert_eq!(dataset_class(&sources), Ok(a.max(b)));
        }
    }
}

#[test]
fn v4_never_moves_and_v3_never_moves_in_zone_n() {
    for zone in ZONES {
        for cleared in InformationClass::ALL {
            assert!(!may_transfer(zone, V4, cleared));
            assert_eq!(may_transfer(zone, V3, cleared), zone == Zone::V3 && cleared >= V3);
        }
    }
}

#[test]
fn a_raised_class_or_a_lowered_clearance_never_widens_a_transfer() {
    for zone in ZONES {
        for data in InformationClass::ALL {
            for cleared in InformationClass::ALL {
                let allowed = may_transfer(zone, data, cleared);
                assert_eq!(allowed, zone.admits(data) && data <= cleared, "{zone} {data} {cleared}");
                assert_eq!(
                    link_state(zone, data, cleared),
                    if allowed {
                        LinkState::Linked
                    } else {
                        LinkState::Suspended
                    }
                );
                for higher in InformationClass::ALL.into_iter().filter(|class| *class >= data) {
                    for lower in InformationClass::ALL.into_iter().filter(|class| *class <= cleared) {
                        assert!(
                            allowed || !may_transfer(zone, higher, lower),
                            "{zone}: {higher} to {lower} allowed while {data} to {cleared} is not"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn raising_a_clearance_needs_a_second_person_and_an_admitted_class() {
    for zone in ZONES {
        for from in InformationClass::ALL {
            for to in InformationClass::ALL {
                for approved in [false, true] {
                    let expected = if !zone.admits(to) {
                        Err(DataAccessError::NotAdmitted(to))
                    } else if to > from && !approved {
                        Err(DataAccessError::SecondPersonNeeded)
                    } else {
                        Ok(())
                    };
                    assert_eq!(check_clearance_change(zone, from, to, approved), expected);
                }
            }
        }
    }
}

#[test]
fn a_clearance_follows_the_keys_held_on_the_unit() {
    let tree = tree();
    let nobody = actor(TEAM_A, vec![]);
    let v2 = actor(TEAM_A, vec![grant(TEAM_A, &[READ_V2])]);
    let v3 = actor(TEAM_A, vec![grant(TEAM_A, &[READ_V3])]);
    for zone in ZONES {
        assert_eq!(clearance_of(&nobody, &tree, zone, TEAM_A), V1);
        assert_eq!(clearance_of(&v2, &tree, zone, TEAM_A), V2);
        assert_eq!(
            clearance_of(&v2, &tree, zone, TEAM_B),
            V1,
            "a key on a sibling gives nothing"
        );
        assert_eq!(
            clearance_of(&v2, &tree, zone, DEPARTMENT),
            V1,
            "a key below gives nothing above"
        );
    }
    assert_eq!(clearance_of(&v3, &tree, Zone::V3, TEAM_A), V3);
    assert_eq!(
        clearance_of(&v3, &tree, Zone::N, TEAM_A),
        V2,
        "V3 implies V2, zone N admits no more"
    );
    let department = actor(DEPARTMENT, vec![grant(DEPARTMENT, &[READ_V2])]);
    assert_eq!(
        clearance_of(&department, &tree, Zone::N, TEAM_B),
        V2,
        "a key covers the units below"
    );
}

#[test]
fn a_clearance_never_exceeds_the_zone_and_more_grants_never_lower_it() {
    let tree = tree();
    let extra = grant(TEAM_A, &[READ_V2, READ_V3]);
    for actor in actors() {
        let mut wider = actor.clone();
        wider.grants.push(extra.clone());
        for zone in ZONES {
            for &unit in &UNITS {
                let clearance = clearance_of(&actor, &tree, zone, unit);
                assert!(zone.admits(clearance), "{zone} {clearance}");
                assert!(clearance <= V3);
                assert!(clearance_of(&wider, &tree, zone, unit) >= clearance);
                if clearance > V1 {
                    let key = read_key(clearance).unwrap();
                    assert!(
                        actor.holds(&tree, key, unit) || (clearance == V2 && actor.holds(&tree, READ_V3, unit)),
                        "{clearance} on {unit} without a key"
                    );
                }
            }
        }
    }
}

/// Checks one actor, zone and pair of sources against the rule, and that
/// raising the first source never makes a hidden dataset visible.
fn check_view(actor: &Actor, tree: &OrgTree, zone: Zone, sources: [Source; 2]) {
    let [first, second] = sources;
    let shown = may_view(actor, tree, zone, &sources);
    let cleared = clearance_of(actor, tree, zone, first.owner) >= first.class
        && clearance_of(actor, tree, zone, second.owner) >= second.class;
    let class = first.class.max(second.class);
    assert_eq!(shown, zone.admits(class) && cleared, "{zone} {sources:?}");
    assert!(!shown || class < V4);
    assert!(!shown || zone == Zone::V3 || class <= V2);
    for raised in InformationClass::ALL.into_iter().filter(|class| *class >= first.class) {
        let raised_sources = [
            Source {
                class: raised,
                owner: first.owner,
            },
            second,
        ];
        assert!(shown || !may_view(actor, tree, zone, &raised_sources));
    }
}

#[test]
fn a_dataset_is_never_shown_below_a_source_class() {
    let tree = tree();
    let owners = [TEAM_A, TEAM_B, DEPARTMENT];
    let sources: Vec<Source> = InformationClass::ALL
        .into_iter()
        .flat_map(|class| owners.into_iter().map(move |owner| Source { class, owner }))
        .collect();
    for actor in actors() {
        for zone in ZONES {
            assert!(!may_view(&actor, &tree, zone, &[]), "no source, no view");
            for &first in &sources {
                for &second in &sources {
                    check_view(&actor, &tree, zone, [first, second]);
                }
            }
        }
    }
}

#[test]
fn open_data_is_shown_to_everyone_signed_in() {
    let tree = tree();
    let nobody = actor(TEAM_B, vec![]);
    let open = [Source {
        class: V1,
        owner: TEAM_A,
    }];
    for zone in ZONES {
        assert!(may_view(&nobody, &tree, zone, &open));
        assert!(!may_view(
            &nobody,
            &tree,
            zone,
            &[Source {
                class: V2,
                owner: TEAM_A
            }]
        ));
    }
}
