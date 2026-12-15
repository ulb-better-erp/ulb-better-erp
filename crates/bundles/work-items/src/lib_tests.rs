use super::{CARDS, FILES, FilesRefusal, KEY, Panel, files_space, state_label};

#[test]
fn the_key_is_the_bundle_name() {
    assert_eq!(KEY, "work-items");
}

#[test]
fn pages_hold_a_hundred_entries() {
    assert_eq!(CARDS, 100);
    assert_eq!(FILES, 100);
}

#[test]
fn the_full_page_shows_thread_details_gitlab_and_files_in_this_order() {
    let keys: Vec<String> = Panel::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(
        keys,
        [
            "thread",
            "details",
            "gitlab",
            "files",
            "links",
            "measure",
            "checklist",
            "history"
        ]
    );
    assert_eq!(Panel::GitLab.key(), "gitlab");
}

#[test]
fn only_closed_is_done_every_other_state_is_open() {
    assert_eq!(state_label("closed"), "erledigt");
    assert_eq!(state_label("opened"), "offen");
    assert_eq!(state_label("reopened"), "offen");
    assert_eq!(state_label(""), "offen");
}

#[test]
fn files_need_the_team_space_with_files_switched_on() {
    assert_eq!(files_space(Some(7), true), Ok(7));
    assert_eq!(files_space(Some(7), false), Err(FilesRefusal::FilesOff));
    assert_eq!(files_space(None, true), Err(FilesRefusal::NoSpace));
    assert_eq!(files_space(None, false), Err(FilesRefusal::NoSpace));
}

#[test]
fn refusals_are_conflicts_with_a_german_reason() {
    for refusal in [FilesRefusal::NoSpace, FilesRefusal::FilesOff] {
        assert_eq!(refusal.status(), 409);
        assert!(refusal.to_string().ends_with('.'), "{refusal}");
    }
    assert!(FilesRefusal::NoSpace.to_string().contains("keinen Raum"));
    assert!(FilesRefusal::FilesOff.to_string().contains("ausgeschaltet"));
}
