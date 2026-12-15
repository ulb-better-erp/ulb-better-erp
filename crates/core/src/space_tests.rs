use super::*;
use crate::InformationClass::{V1, V2, V3, V4};

fn claim(slot: Slot, bundle: &str, path: &str) -> SlotClaim {
    SlotClaim {
        slot,
        bundle: bundle.into(),
        path: path.into(),
    }
}

const VIEWS: [(&str, &str); 4] = [
    ("board", "/board"),
    ("wiki", "/wiki"),
    ("files", "/files"),
    ("chat", "/chat"),
];
const BUNDLES: [&str; 4] = ["board", "wiki", "files", "chat"];

fn all_four() -> Vec<SlotClaim> {
    vec![
        claim(Slot::Chat, "chat", "/chat/spaces/{space_id}"),
        claim(Slot::Wiki, "wiki", "/wiki/spaces/{space_id}"),
        claim(Slot::Board, "board", "/board/spaces/{space_id}"),
        claim(Slot::Files, "files", "/files/spaces/{space_id}"),
    ]
}

// req: GRD-06.1
#[test]
fn slots_are_board_items_desk_wiki_files_chat_in_this_order() {
    let keys: Vec<&str> = Slot::ALL.iter().map(|slot| slot.key()).collect();
    assert_eq!(keys, ["board", "items", "desk", "wiki", "files", "chat"]);
    for slot in Slot::ALL {
        assert_eq!(slot.key().parse::<Slot>(), Ok(slot));
    }
    assert!("calendar".parse::<Slot>().is_err());
}

// req: GRD-11.1
#[test]
fn a_space_belongs_to_a_team_that_owns_services() {
    assert_eq!(check_owner(true, false), Ok(()));
    assert_eq!(check_owner(false, false), Err(SpaceError::NotATeam));
}

#[test]
fn a_team_has_one_space() {
    assert_eq!(check_owner(true, true), Err(SpaceError::TeamHasSpace));
}

#[test]
fn zone_n_takes_v1_and_v2_spaces_only() {
    assert_eq!(check_class(None, V1, Zone::N), Ok(()));
    assert_eq!(check_class(None, V2, Zone::N), Ok(()));
    assert_eq!(
        check_class(None, V3, Zone::N),
        Err(SpaceError::ClassRefused {
            class: V3,
            zone: Zone::N
        })
    );
}

#[test]
fn zone_v3_takes_v3_spaces_and_no_class_takes_v4() {
    assert_eq!(check_class(None, V3, Zone::V3), Ok(()));
    for zone in [Zone::N, Zone::V3] {
        assert_eq!(
            check_class(None, V4, zone),
            Err(SpaceError::ClassRefused { class: V4, zone })
        );
    }
}

#[test]
fn a_class_is_raised_never_lowered() {
    assert_eq!(check_class(Some(V1), V2, Zone::N), Ok(()));
    assert_eq!(check_class(Some(V2), V2, Zone::N), Ok(()));
    assert_eq!(check_class(Some(V2), V3, Zone::V3), Ok(()));
    assert_eq!(
        check_class(Some(V2), V1, Zone::N),
        Err(SpaceError::ClassLowered { from: V2, to: V1 })
    );
    assert_eq!(
        check_class(Some(V3), V2, Zone::V3),
        Err(SpaceError::ClassLowered { from: V3, to: V2 })
    );
    // Raising into a class the zone refuses is still refused.
    assert_eq!(
        check_class(Some(V2), V3, Zone::N),
        Err(SpaceError::ClassRefused {
            class: V3,
            zone: Zone::N
        })
    );
}

#[test]
fn names_are_trimmed_and_between_1_and_100_characters() {
    assert_eq!(check_name("  Team Discovery  "), Ok("Team Discovery".to_owned()));
    assert_eq!(check_name("   "), Err(SpaceError::EmptyName));
    assert_eq!(check_name(&"ä".repeat(100)), Ok("ä".repeat(100)));
    assert_eq!(
        check_name(&"ä".repeat(101)),
        Err(SpaceError::NameTooLong(MAX_NAME_CHARS))
    );
}

#[test]
fn section_names_are_unique_in_a_space_ignoring_case() {
    let existing = ["Katalog".to_owned(), "Discovery".to_owned()];
    assert_eq!(check_section_name(" Fernleihe ", &existing), Ok("Fernleihe".to_owned()));
    assert_eq!(
        check_section_name("katalog", &existing),
        Err(SpaceError::DuplicateSection("katalog".to_owned()))
    );
    assert_eq!(check_section_name("", &existing), Err(SpaceError::EmptyName));
}

#[test]
fn every_switched_on_slot_shows_in_slot_order_with_its_link() {
    let shown = visible_slots(&all_four(), 7, |_| true);
    let pairs: Vec<(Slot, &str)> = shown.iter().map(|(slot, href)| (*slot, href.as_str())).collect();
    assert_eq!(
        pairs,
        [
            (Slot::Board, "/board/spaces/7"),
            (Slot::Wiki, "/wiki/spaces/7"),
            (Slot::Files, "/files/spaces/7"),
            (Slot::Chat, "/chat/spaces/7"),
        ]
    );
}

#[test]
fn a_slot_of_a_switched_off_bundle_is_hidden() {
    let shown = visible_slots(&all_four(), 7, |bundle| bundle != "wiki");
    let slots: Vec<Slot> = shown.iter().map(|(slot, _)| *slot).collect();
    assert_eq!(slots, [Slot::Board, Slot::Files, Slot::Chat]);
}

#[test]
fn a_slot_no_bundle_fills_is_hidden() {
    let claims = [claim(Slot::Chat, "chat", "/chat/spaces/{space_id}")];
    let shown = visible_slots(&claims, 3, |_| true);
    assert_eq!(shown, [(Slot::Chat, "/chat/spaces/3".to_owned())]);
    assert_eq!(visible_slots(&[], 3, |_| true), []);
}

#[test]
fn valid_slot_claims_pass_the_start_check() {
    assert_eq!(check_slots(&all_four(), &BUNDLES, &VIEWS), []);
}

#[test]
fn a_slot_is_filled_by_one_bundle_only() {
    let mut claims = all_four();
    claims.push(claim(Slot::Wiki, "files", "/files/spaces/{space_id}/wiki"));
    assert_eq!(
        check_slots(&claims, &BUNDLES, &VIEWS),
        [SlotError::Taken {
            slot: Slot::Wiki,
            first: "wiki".into(),
            second: "files".into()
        }]
    );
}

#[test]
fn a_slot_needs_a_registered_bundle() {
    let claims = [claim(Slot::Board, "kanban", "/kanban/spaces/{space_id}")];
    assert_eq!(
        check_slots(&claims, &BUNDLES, &VIEWS),
        [SlotError::UnknownBundle {
            slot: Slot::Board,
            bundle: "kanban".into()
        }]
    );
}

#[test]
fn a_slot_path_names_the_space_and_lies_under_the_bundles_views() {
    // Without {space_id} the bundle's space switch could not hide it.
    let no_space = [claim(Slot::Board, "board", "/board/all")];
    // Outside the views prefix, the switch middleware does not cover it.
    let outside = [claim(Slot::Board, "board", "/spaces/{space_id}/board")];
    // A prefix that only starts alike is another bundle's.
    let lookalike = [claim(Slot::Board, "board", "/boards/{space_id}")];
    // The core and a bundle without views have no page to show.
    let no_views = [claim(Slot::Board, "core", "/board/{space_id}")];
    for claims in [&no_space[..], &outside, &lookalike] {
        assert_eq!(
            check_slots(claims, &BUNDLES, &VIEWS),
            [SlotError::Path {
                slot: Slot::Board,
                bundle: "board".into(),
                path: claims[0].path.clone()
            }],
            "{}",
            claims[0].path
        );
    }
    assert_eq!(
        check_slots(&no_views, &["core"], &VIEWS),
        [SlotError::Path {
            slot: Slot::Board,
            bundle: "core".into(),
            path: "/board/{space_id}".into()
        }]
    );
}

#[test]
fn errors_name_what_is_wrong() {
    assert_eq!(
        SpaceError::ClassRefused {
            class: V3,
            zone: Zone::N
        }
        .to_string(),
        "a V3 space is not allowed in zone N"
    );
    assert_eq!(
        SpaceError::ClassLowered { from: V2, to: V1 }.to_string(),
        "the class of a space is only raised, never lowered (V2 to V1)"
    );
    assert_eq!(
        SpaceError::NotATeam.to_string(),
        "a space belongs to a team: the unit's level does not own services"
    );
    assert_eq!(SpaceError::TeamHasSpace.to_string(), "the team has a space already");
}
