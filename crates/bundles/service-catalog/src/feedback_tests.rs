use super::{check_due, check_text, open};

#[test]
fn a_text_is_trimmed_and_bounded() {
    assert_eq!(check_text("  Passt das?  ", 20), Ok("Passt das?".to_owned()));
    assert_eq!(check_text("Zeile\nzwei\tTab", 20), Ok("Zeile\nzwei\tTab".to_owned()));
    assert!(check_text("   ", 20).is_err());
    assert!(check_text("a\u{7}b", 20).is_err());
    assert_eq!(check_text(&"x".repeat(20), 20).map(|text| text.len()), Ok(20));
    assert!(check_text(&"x".repeat(21), 20).is_err());
}

#[test]
fn a_deadline_lies_from_today_to_a_year_ahead() {
    let today = "2026-12-22";
    assert_eq!(check_due("2026-12-22", today), Ok(()));
    assert_eq!(check_due("2027-12-22", today), Ok(()));
    assert!(check_due("2027-12-23", today).is_err(), "more than a year");
    assert!(check_due("2026-12-21", today).is_err(), "past");
    for wrong in [
        "2027-02-29",
        "2027-13-01",
        "2027-04-31",
        "2027-00-10",
        "2027-01-00",
        "27-01-01",
        "2027/01/01",
        "2027-1-011",
        "2027-01-011",
        "2027/01-01",
        "2027-01/01",
    ] {
        assert!(check_due(wrong, today).is_err(), "{wrong}");
    }
}

#[test]
fn an_answer_is_taken_up_to_the_deadline() {
    assert!(open("2026-12-22", "2026-12-22"));
    assert!(open("2026-12-23", "2026-12-22"));
    assert!(!open("2026-12-21", "2026-12-22"));
}

#[test]
fn leap_days_and_month_lengths_count() {
    assert_eq!(check_due("2028-02-29", "2027-12-01"), Ok(()), "a leap day");
    assert!(check_due("2100-02-29", "2099-12-01").is_err(), "no leap day in 2100");
    assert_eq!(check_due("2000-02-29", "1999-12-01"), Ok(()), "a leap day in 2000");
    for month in ["01", "03", "05", "07", "08", "10", "12"] {
        assert_eq!(check_due(&format!("2027-{month}-31"), "2026-12-31"), Ok(()), "{month}");
    }
    for month in ["04", "06", "09", "11"] {
        assert!(check_due(&format!("2027-{month}-31"), "2026-12-31").is_err(), "{month}");
        assert_eq!(check_due(&format!("2027-{month}-30"), "2026-12-31"), Ok(()), "{month}");
    }
    assert_eq!(check_due("2027-02-28", "2026-12-31"), Ok(()));
}

#[test]
fn a_text_never_holds_direction_or_format_characters() {
    for c in [
        '\u{202E}', '\u{2066}', '\u{2069}', '\u{2028}', '\u{2029}', '\u{200B}', '\u{200F}', '\u{FEFF}', '\u{061C}',
        '\u{2060}',
    ] {
        assert!(check_text(&format!("Ja{c}Nein"), 20).is_err(), "{:X}", u32::from(c));
    }
    assert_eq!(check_text("Grüße – „Ja“", 20), Ok("Grüße – „Ja“".to_owned()));
}
