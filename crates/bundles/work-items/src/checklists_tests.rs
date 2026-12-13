use super::{ChecklistError, MAX_ENTRIES, MAX_TEXT_CHARS, check_room, check_text, progress};

#[test]
fn texts_are_trimmed_one_line_and_bounded() {
    assert_eq!(check_text("  Tests schreiben "), Ok("Tests schreiben".to_owned()));
    assert_eq!(check_text("   "), Err(ChecklistError::Empty));
    assert_eq!(check_text(""), Err(ChecklistError::Empty));
    assert_eq!(check_text("a\nb"), Err(ChecklistError::Control));
    assert_eq!(check_text("a\u{7}b"), Err(ChecklistError::Control));
    let longest = "ä".repeat(MAX_TEXT_CHARS);
    assert_eq!(check_text(&longest), Ok(longest.clone()));
    assert_eq!(check_text(&format!("{longest}x")), Err(ChecklistError::TooLong));
}

#[test]
fn a_checklist_holds_at_most_a_hundred_entries() {
    assert_eq!(MAX_ENTRIES, 100);
    assert_eq!(check_room(0), Ok(()));
    assert_eq!(check_room(MAX_ENTRIES - 1), Ok(()));
    assert_eq!(check_room(MAX_ENTRIES), Err(ChecklistError::Full));
}

#[test]
fn progress_counts_done_and_all_entries() {
    assert_eq!(progress([]), (0, 0));
    assert_eq!(progress([true, false, true]), (2, 3));
    assert_eq!(progress([false]), (0, 1));
}

#[test]
fn messages_name_the_limits() {
    assert!(
        ChecklistError::TooLong
            .to_string()
            .contains(&MAX_TEXT_CHARS.to_string())
    );
    assert!(ChecklistError::Full.to_string().contains(&MAX_ENTRIES.to_string()));
}
