//! Feedback on a service draft (SLC-09.10, SLC-09.11,
//! `okf/requirements/slc/SLC-09.md`): the product owner asks named
//! stakeholders a question with a deadline; each answers until it passes.

/// Longest question, in characters.
pub const MAX_QUESTION: usize = 500;
/// Longest answer, in characters.
pub const MAX_ANSWER: usize = 2000;
/// Most persons asked at once.
pub const MAX_ASKED: usize = 30;
/// Most questions of a draft still open at once [V].
pub const MAX_OPEN: usize = 20;

/// A text of 1 to `max` characters, trimmed, without control characters
/// other than line breaks and tabs, and without the direction and format
/// characters that could make an answer look like another line.
///
/// # Errors
///
/// What is wrong, in German.
pub fn check_text(text: &str, max: usize) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Der Text fehlt.".to_owned());
    }
    if text.chars().count() > max {
        return Err(format!("Der Text hat mehr als {max} Zeichen."));
    }
    if text
        .chars()
        .any(|c| (c.is_control() && c != '\n' && c != '\r' && c != '\t') || hidden_format(c))
    {
        return Err("Der Text enthält Steuerzeichen oder unsichtbare Zeichen.".to_owned());
    }
    Ok(text.to_owned())
}

/// Direction marks, isolates and overrides, zero-width characters and the
/// line and paragraph separators.
const fn hidden_format(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}')
}

const fn leap(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// The date `due` (`YYYY-MM-DD`) if it is real.
fn parse(due: &str) -> Option<(u32, u32, u32)> {
    let bytes = due.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = due.get(range)?;
        if part.bytes().all(|b| b.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap(year) => 29,
        2 => 28,
        _ => return None,
    };
    (1..=days).contains(&day).then_some((year, month, day))
}

/// Checks the deadline `due` against `today` (both `YYYY-MM-DD`): a real
/// date from today to a year ahead.
///
/// # Errors
///
/// What is wrong, in German.
pub fn check_due(due: &str, today: &str) -> Result<(), String> {
    let Some((year, month, day)) = parse(due) else {
        return Err("Die Frist ist kein Datum (JJJJ-MM-TT).".to_owned());
    };
    let (this_year, rest) = today.split_at(4.min(today.len()));
    let latest = format!("{}{rest}", this_year.parse::<u32>().unwrap_or(0) + 1);
    let due = format!("{year:04}-{month:02}-{day:02}");
    if due.as_str() < today {
        return Err("Die Frist liegt in der Vergangenheit.".to_owned());
    }
    if due > latest {
        return Err("Die Frist liegt mehr als ein Jahr voraus.".to_owned());
    }
    Ok(())
}

/// Whether an answer is still taken on `today`: up to and with the deadline.
#[must_use]
pub fn open(due: &str, today: &str) -> bool {
    today <= due
}

#[cfg(test)]
#[path = "feedback_tests.rs"]
mod tests;
