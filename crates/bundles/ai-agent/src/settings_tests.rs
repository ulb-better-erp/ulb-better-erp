//! The admin's configuration and the daily budget: every boundary exact,
//! every character class of names and keys, normalisation of the result.

use crate::rules::{NameError, check_name};

use super::*;

/// A configuration that passes, switched on.
fn valid() -> SettingsInput {
    SettingsInput {
        name: "Robo".to_owned(),
        enabled: true,
        provider: "openai".to_owned(),
        model: "gpt-5".to_owned(),
        instructions: "Antworte knapp.".to_owned(),
        allow_list: vec!["tickets.index".to_owned()],
        daily_tokens: DEFAULT_DAILY_TOKENS,
    }
}

fn with(change: impl FnOnce(&mut SettingsInput)) -> Result<Settings, SettingsError> {
    let mut input = valid();
    change(&mut input);
    check(&input)
}

/// Characters to try in every position: all of ASCII and a few others.
fn characters() -> impl Iterator<Item = char> {
    (0u8..=127)
        .map(char::from)
        .chain(['ä', 'ß', 'É', '\u{a0}', '\u{2028}', '٣'])
}

fn command_tail(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'
}

#[test]
fn the_limits_are_the_agreed_ones() {
    assert_eq!(MAX_INSTRUCTIONS, 8000);
    assert_eq!(MAX_ALLOW_LIST, 200);
    assert_eq!(DEFAULT_DAILY_TOKENS, 200_000);
    assert_eq!(MIN_DAILY_TOKENS, 1_000);
    assert_eq!(MAX_DAILY_TOKENS, 10_000_000);
    const { assert!(MIN_DAILY_TOKENS <= DEFAULT_DAILY_TOKENS && DEFAULT_DAILY_TOKENS <= MAX_DAILY_TOKENS) };
}

#[test]
fn a_valid_configuration_passes_unchanged() {
    let settings = check(&valid()).expect("valid");
    assert_eq!(
        settings,
        Settings {
            name: "Robo".to_owned(),
            enabled: true,
            provider: "openai".to_owned(),
            model: "gpt-5".to_owned(),
            instructions: "Antworte knapp.".to_owned(),
            allow_list: vec!["tickets.index".to_owned()],
            daily_tokens: DEFAULT_DAILY_TOKENS,
        }
    );
}

#[test]
fn name_model_and_instructions_are_trimmed_the_allow_list_sorted_and_unique() {
    let settings = with(|input| {
        input.name = "  Robo \n".to_owned();
        input.model = " \tgpt-5  ".to_owned();
        input.instructions = "\n  Zeile eins\nZeile zwei  \n".to_owned();
        input.allow_list = ["wiki.read", "a.b", "wiki.read", "tickets.index", "a.b"]
            .map(str::to_owned)
            .to_vec();
    })
    .expect("valid");
    assert_eq!(settings.name, "Robo");
    assert_eq!(settings.model, "gpt-5");
    assert_eq!(settings.instructions, "Zeile eins\nZeile zwei");
    assert_eq!(settings.allow_list, ["a.b", "tickets.index", "wiki.read"]);
}

#[test]
fn the_name_follows_the_name_rule() {
    let long = "a".repeat(crate::rules::MAX_NAME_CHARS + 1);
    let exact = "b".repeat(crate::rules::MAX_NAME_CHARS);
    for name in [
        "",
        " \t",
        "a b",
        "Robo!",
        "@robo",
        long.as_str(),
        exact.as_str(),
        " Bot_2-x ",
        "Zoë",
    ] {
        let got = with(|input| input.name = name.to_owned()).map(|settings| settings.name);
        assert_eq!(got, check_name(name).map_err(SettingsError::Name), "{name:?}");
    }
    assert_eq!(
        with(|input| input.name = String::new()),
        Err(SettingsError::Name(NameError::Empty))
    );
}

#[test]
fn a_provider_key_starts_with_a_lowercase_letter_then_lowercase_digits_underscore_dash() {
    for c in characters() {
        let tail = c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-';
        let got = with(|input| input.provider = format!("a{c}"));
        assert_eq!(got.is_ok(), tail, "tail {c:?}: {got:?}");
        if !tail {
            assert_eq!(got, Err(SettingsError::Provider), "tail {c:?}");
        }
        let got = with(|input| input.provider = format!("{c}a"));
        assert_eq!(got.is_ok(), c.is_ascii_lowercase(), "head {c:?}: {got:?}");
    }
}

#[test]
fn a_provider_key_has_at_most_64_characters() {
    for (length, ok) in [(1, true), (63, true), (64, true), (65, false), (200, false)] {
        let key = format!("p{}", "x".repeat(length - 1));
        let got = with(|input| input.provider = key.clone());
        assert_eq!(got.is_ok(), ok, "{length}: {got:?}");
        if ok {
            assert_eq!(got.expect("ok").provider, key);
        } else {
            assert_eq!(got, Err(SettingsError::Provider), "{length}");
        }
    }
    assert_eq!(
        with(|input| input.provider = "azure-openai_2".to_owned()).map(|s| s.provider),
        Ok("azure-openai_2".to_owned())
    );
}

#[test]
fn a_model_has_at_most_128_characters_after_trimming() {
    for (body, ok) in [
        ("m".repeat(128), true),
        ("m".repeat(129), false),
        ("ü".repeat(128), true),
        ("ü".repeat(129), false),
        (format!("  {}\n", "m".repeat(128)), true),
        (format!(" {} ", "m".repeat(129)), false),
    ] {
        let got = with(|input| input.model = body.clone());
        assert_eq!(got.is_ok(), ok, "{} chars: {got:?}", body.chars().count());
        if ok {
            assert_eq!(got.expect("ok").model, body.trim());
        } else {
            assert_eq!(got, Err(SettingsError::Model));
        }
    }
}

#[test]
fn a_model_holds_no_control_character() {
    for c in characters().chain(['\u{80}', '\u{9f}']) {
        let model = format!("gpt{c}5");
        let got = with(|input| input.model = model.clone());
        if c.is_control() {
            assert_eq!(got, Err(SettingsError::Model), "{c:?}");
        } else if !c.is_whitespace() || c == ' ' {
            assert_eq!(got.map(|s| s.model), Ok(model), "{c:?}");
        }
    }
    assert_eq!(
        with(|input| input.model = "claude-opus 5.5:latest/@x".to_owned()).map(|s| s.model),
        Ok("claude-opus 5.5:latest/@x".to_owned())
    );
}

#[test]
fn instructions_have_at_most_8000_characters_after_trimming() {
    for (body, ok) in [
        ("x".repeat(MAX_INSTRUCTIONS), true),
        ("x".repeat(MAX_INSTRUCTIONS + 1), false),
        ("ü".repeat(MAX_INSTRUCTIONS), true),
        ("ü".repeat(MAX_INSTRUCTIONS + 1), false),
        (format!("\n {} \n", "x".repeat(MAX_INSTRUCTIONS)), true),
        (String::new(), true),
    ] {
        let got = with(|input| input.instructions = body.clone());
        assert_eq!(got.is_ok(), ok, "{} chars: {got:?}", body.chars().count());
        if ok {
            assert_eq!(got.expect("ok").instructions, body.trim());
        } else {
            assert_eq!(got, Err(SettingsError::Instructions));
        }
    }
}

#[test]
fn command_names_are_dotted_lowercase_segments() {
    for name in [
        "a",
        "a_",
        "tickets.index",
        "bi_platform.datasets.show",
        "a1.b_2.c__3",
        "x.y.z.w",
    ] {
        assert!(is_command_name(name), "{name:?}");
    }
    for name in [
        "",
        ".",
        "a.",
        ".a",
        "a..b",
        "A",
        "tickets.Index",
        "bi-platform.x",
        "1a",
        "a.1b",
        "_a",
        "a._b",
        "a b",
        " a",
        "a ",
        "a.b\n",
        "ä",
    ] {
        assert!(!is_command_name(name), "{name:?}");
    }
}

#[test]
fn every_character_class_of_a_command_name() {
    for c in characters() {
        assert_eq!(is_command_name(&format!("a{c}")), command_tail(c), "tail {c:?}");
        assert_eq!(is_command_name(&format!("{c}a")), c.is_ascii_lowercase(), "head {c:?}");
        assert_eq!(
            is_command_name(&format!("ab.{c}")),
            c.is_ascii_lowercase(),
            "segment head {c:?}"
        );
        assert_eq!(
            is_command_name(&format!("ab.c{c}")),
            command_tail(c),
            "segment tail {c:?}"
        );
    }
}

#[test]
fn a_command_name_has_at_most_96_characters() {
    assert_eq!(MAX_COMMAND_CHARS, 96);
    assert!(is_command_name(&"a".repeat(96)));
    assert!(!is_command_name(&"a".repeat(97)));
    let dotted = format!("{}.{}", "a".repeat(47), "b".repeat(48));
    assert_eq!(dotted.len(), 96);
    assert!(is_command_name(&dotted));
    assert!(!is_command_name(&format!("{dotted}c")));
    assert!(!is_command_name(&format!("{dotted}.c")));
}

#[test]
fn an_allow_list_entry_must_be_a_command_name() {
    for entry in ["Tickets.Index", "tickets..index", "tickets-index", ""] {
        let got = with(|input| input.allow_list = vec!["wiki.read".to_owned(), entry.to_owned()]);
        assert_eq!(got, Err(SettingsError::AllowList(entry.to_owned())), "{entry:?}");
    }
    let got = with(|input| input.allow_list = vec![" tickets.index".to_owned()]);
    assert!(matches!(got, Err(SettingsError::AllowList(_))), "{got:?}");
    assert_eq!(
        with(|input| input.allow_list = Vec::new()).map(|s| s.allow_list),
        Ok(Vec::new())
    );
}

fn distinct(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("bundle.command_{i:03}")).collect()
}

#[test]
fn the_allow_list_holds_at_most_200_distinct_commands() {
    let exact = with(|input| input.allow_list = distinct(MAX_ALLOW_LIST)).expect("200 distinct");
    assert_eq!(exact.allow_list, distinct(MAX_ALLOW_LIST));
    assert_eq!(
        with(|input| input.allow_list = distinct(MAX_ALLOW_LIST + 1)),
        Err(SettingsError::TooManyTools)
    );
    let mut doubled = distinct(MAX_ALLOW_LIST);
    doubled.extend(distinct(MAX_ALLOW_LIST));
    doubled.reverse();
    let counted_once = with(|input| input.allow_list = doubled).expect("duplicates count once");
    assert_eq!(counted_once.allow_list, distinct(MAX_ALLOW_LIST));
}

#[test]
fn the_daily_limit_lies_within_min_and_max_inclusive() {
    for (tokens, ok) in [
        (0, false),
        (MIN_DAILY_TOKENS - 1, false),
        (MIN_DAILY_TOKENS, true),
        (MIN_DAILY_TOKENS + 1, true),
        (MAX_DAILY_TOKENS - 1, true),
        (MAX_DAILY_TOKENS, true),
        (MAX_DAILY_TOKENS + 1, false),
        (u64::MAX, false),
    ] {
        let got = with(|input| input.daily_tokens = tokens);
        if ok {
            assert_eq!(got.map(|s| s.daily_tokens), Ok(tokens), "{tokens}");
        } else {
            assert_eq!(got, Err(SettingsError::DailyTokens), "{tokens}");
        }
    }
}

#[test]
fn switched_on_needs_provider_and_model() {
    for (provider, model, ok) in [
        ("openai", "gpt-5", true),
        ("", "gpt-5", false),
        ("openai", "", false),
        ("openai", " \t ", false),
        ("", "", false),
    ] {
        let got = with(|input| {
            input.provider = provider.to_owned();
            input.model = model.to_owned();
        });
        assert_eq!(got.is_ok(), ok, "{provider:?} {model:?}: {got:?}");
        if !ok {
            assert_eq!(got, Err(SettingsError::NotConfigured), "{provider:?} {model:?}");
        }
    }
}

#[test]
fn switched_off_may_leave_provider_and_model_empty() {
    let settings = with(|input| {
        input.enabled = false;
        input.provider = String::new();
        input.model = "  ".to_owned();
    })
    .expect("off needs neither");
    assert!(!settings.enabled);
    assert_eq!((settings.provider.as_str(), settings.model.as_str()), ("", ""));
    let kept = with(|input| input.enabled = false).expect("off with both");
    assert!(!kept.enabled);
    assert_eq!(kept.provider, "openai");
}

#[test]
fn tokens_left_never_go_below_zero() {
    for limit in 0..24u64 {
        for used in 0..24u64 {
            let expected = u64::try_from(i128::from(limit) - i128::from(used)).unwrap_or(0);
            assert_eq!(tokens_left(limit, used), expected, "{limit} {used}");
        }
    }
    assert_eq!(tokens_left(u64::MAX, 0), u64::MAX);
    assert_eq!(tokens_left(5, u64::MAX), 0);
    assert_eq!(tokens_left(u64::MAX, u64::MAX), 0);
}

#[test]
fn the_day_changes_exactly_at_utc_midnight_also_before_1970() {
    for day in -3i64..=3 {
        let start = day * 86_400;
        assert_eq!(day_number(start), day, "start of {day}");
        assert_eq!(day_number(start + 86_399), day, "end of {day}");
        assert_eq!(day_number(start - 1), day - 1, "before {day}");
    }
    assert_eq!(day_number(-1), -1);
    assert_eq!(day_number(1_766_102_400), 20_441);
    assert_eq!(day_number(i64::MAX), i64::MAX / 86_400);
    assert_eq!(day_number(i64::MIN), i64::MIN.div_euclid(86_400));
}
