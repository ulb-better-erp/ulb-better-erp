//! The audience rules (#994): who counts as the asker, when tools are
//! offered, which calls run and how much of a result goes into the turn.

use ulb_core::InformationClass::{V1, V2, V3, V4};

use super::*;

#[test]
fn only_the_asker_and_the_agents_answers_to_them_are_not_others() {
    assert_eq!(speaker(7, Some(7), false, None), Speaker::Asker);
    assert_eq!(speaker(7, Some(8), false, None), Speaker::Other);
    assert_eq!(
        speaker(7, None, false, None),
        Speaker::Other,
        "an entry without an author"
    );
    assert_eq!(speaker(7, None, true, Some(7)), Speaker::AgentForAsker);
    assert_eq!(
        speaker(7, None, true, Some(8)),
        Speaker::Other,
        "steered by another person"
    );
    assert_eq!(speaker(7, None, true, None), Speaker::Other);
    // An agent entry is never the asker's own, whatever its author says.
    assert_eq!(speaker(7, Some(7), true, None), Speaker::Other);
    assert_eq!(speaker(7, Some(7), true, Some(7)), Speaker::AgentForAsker);
}

#[test]
fn only_the_askers_entries_get_the_asker_frame() {
    assert_eq!(frame_of(Speaker::Asker), "asker");
    for other in [Speaker::Other, Speaker::AgentForAsker] {
        assert_eq!(frame_of(other), "chat");
    }
    assert_ne!(ASKER_FRAME, CHAT_FRAME);
}

#[test]
fn one_entry_of_anyone_else_takes_every_tool_away() {
    let own = [Speaker::Asker, Speaker::AgentForAsker, Speaker::Asker];
    assert_eq!(
        audience_of(3, &own),
        Audience::Space {
            id: 3,
            only_asker: true
        }
    );
    assert_eq!(tools_for(audience_of(3, &own)), Tools::OfSpace(3));
    assert_eq!(tools_for(audience_of(3, &[])), Tools::OfSpace(3));
    // Wherever the other entry stands.
    for at in 0..=own.len() {
        let mut mixed = own.to_vec();
        mixed.insert(at, Speaker::Other);
        assert_eq!(tools_for(audience_of(3, &mixed)), Tools::None, "other entry at {at}");
    }
    assert_eq!(tools_for(Audience::AskerAlone), Tools::All);
}

#[test]
fn in_a_space_only_commands_of_that_very_space_are_offered_and_run() {
    assert!(offers(Tools::All, true) && offers(Tools::All, false));
    assert!(offers(Tools::OfSpace(3), true));
    assert!(!offers(Tools::OfSpace(3), false), "a command of the instance");
    assert!(!offers(Tools::None, true) && !offers(Tools::None, false));

    assert!(may_call(Tools::All, None) && may_call(Tools::All, Some(9)));
    assert!(may_call(Tools::OfSpace(3), Some(3)));
    assert!(!may_call(Tools::OfSpace(3), Some(4)), "another space");
    assert!(!may_call(Tools::OfSpace(3), None), "an object of no space");
    assert!(!may_call(Tools::None, Some(3)) && !may_call(Tools::None, None));
}

#[test]
fn after_a_round_of_results_a_space_gets_no_further_tool() {
    assert_eq!(after_results(Tools::All), Tools::All);
    assert_eq!(after_results(Tools::OfSpace(3)), Tools::None);
    assert_eq!(after_results(Tools::None), Tools::None);
}

#[test]
fn a_result_in_a_space_is_full_only_up_to_the_class_of_a_chat_message() {
    let space = Audience::Space {
        id: 1,
        only_asker: true,
    };
    for cleared in [V1, V2, V3, V4] {
        assert_eq!(ceiling(Audience::AskerAlone, cleared), cleared);
        assert!(ceiling(space, cleared) <= V2, "{cleared:?}");
        assert!(ceiling(space, cleared) <= cleared, "{cleared:?}");
    }
    assert_eq!(ceiling(space, V1), V1);
    assert_eq!(ceiling(space, V3), V2);
}

#[test]
fn the_platforms_rules_stand_before_the_administrators_instructions() {
    for tools in [Tools::All, Tools::OfSpace(1), Tools::None] {
        let text = system_text(tools, "Antworte knapp.");
        assert!(text.starts_with(FRAMES_NOTE), "{text}");
        assert!(text.ends_with("\n\nAntworte knapp."), "{text}");
        assert_eq!(text.contains(SPACE_NOTE), tools == Tools::OfSpace(1), "{text}");
        assert_eq!(text.contains(NO_TOOLS_NOTE), tools == Tools::None, "{text}");
    }
}

#[test]
fn the_system_text_is_exactly_rules_place_and_instructions() {
    assert_eq!(system_text(Tools::All, "A"), format!("{FRAMES_NOTE}\n\nA"));
    assert_eq!(
        system_text(Tools::OfSpace(42), "A"),
        format!("{FRAMES_NOTE}\n\n{SPACE_NOTE} Dieser Raum hat die space_id 42.\n\nA"),
        "the model learns which space its tools take"
    );
    assert_eq!(
        system_text(Tools::None, "A"),
        format!("{FRAMES_NOTE}\n\n{NO_TOOLS_NOTE}\n\nA")
    );
    assert_eq!(system_text(Tools::All, ""), FRAMES_NOTE, "no empty part");
    assert!(FRAMES_NOTE.contains(&format!("name=\"{ASKER_FRAME}\"")));
}
