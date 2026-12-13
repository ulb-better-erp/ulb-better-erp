//! Checklists on work items and other artifacts that register them
//! (WI-04, #23): ordered entries with a text and a done mark.

/// Most entries one checklist holds.
pub const MAX_ENTRIES: usize = 100;

/// Most characters of one entry.
pub const MAX_TEXT_CHARS: usize = 500;

/// Why an entry is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChecklistError {
    /// Empty after trimming.
    #[error("Der Eintrag braucht einen Text.")]
    Empty,
    /// Longer than [`MAX_TEXT_CHARS`].
    #[error("Ein Eintrag hat höchstens 500 Zeichen.")]
    TooLong,
    /// A control character other than none: entries are one line.
    #[error("Ein Eintrag ist eine Zeile ohne Steuerzeichen.")]
    Control,
    /// The checklist has [`MAX_ENTRIES`] already.
    #[error("Eine Checkliste hat höchstens 100 Einträge.")]
    Full,
}

/// The trimmed text of a new or changed entry.
///
/// # Errors
///
/// [`ChecklistError::Empty`], [`ChecklistError::TooLong`] or
/// [`ChecklistError::Control`].
pub fn check_text(text: &str) -> Result<String, ChecklistError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ChecklistError::Empty);
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(ChecklistError::TooLong);
    }
    if text.chars().any(char::is_control) {
        return Err(ChecklistError::Control);
    }
    Ok(text.to_owned())
}

/// Whether one more entry fits after `count` entries.
///
/// # Errors
///
/// [`ChecklistError::Full`] at [`MAX_ENTRIES`].
pub const fn check_room(count: usize) -> Result<(), ChecklistError> {
    if count >= MAX_ENTRIES {
        Err(ChecklistError::Full)
    } else {
        Ok(())
    }
}

/// Done and total entries, such as "2 von 5" on a card.
#[must_use]
pub fn progress(done: impl IntoIterator<Item = bool>) -> (usize, usize) {
    done.into_iter().fold((0, 0), |(finished, total), entry| {
        (finished + usize::from(entry), total + 1)
    })
}

#[cfg(test)]
#[path = "checklists_tests.rs"]
mod tests;
