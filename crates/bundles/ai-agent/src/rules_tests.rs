//! The agent's pure rules: tool selection, run or propose, the proposal
//! lifecycle with its exact expiry, disclosure per class, the `@` mention
//! and the agent's name.

use std::collections::BTreeSet;

use ulb_core::InformationClass;

use super::*;

const NAMES: [&str; 4] = ["wiki.read", "ticket.list", "ticket.close", "user.delete"];

/// Every subset of `NAMES`, by bit mask.
fn subset(mask: u32) -> Vec<&'static str> {
    NAMES
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, n)| *n)
        .collect()
}

#[test]
fn tools_are_the_sorted_intersection_for_every_combination() {
    for allow_mask in 0..16 {
        for permit_mask in 0..16 {
            let allow = subset(allow_mask);
            let mut permitted = subset(permit_mask);
            permitted.extend(subset(permit_mask)); // duplicates
            permitted.reverse();
            let got = select_tools(&allow, &permitted);
            let a: BTreeSet<_> = allow.iter().map(|s| (*s).to_owned()).collect();
            let p: BTreeSet<_> = permitted.iter().map(|s| (*s).to_owned()).collect();
            let expected: Vec<_> = a.intersection(&p).cloned().collect();
            assert_eq!(got, expected, "allow {allow:?} permitted {permitted:?}");
        }
    }
}

#[test]
fn tool_names_match_exactly() {
    assert_eq!(
        select_tools(&["wiki.read"], &["Wiki.Read", "wiki.read "]),
        Vec::<String>::new()
    );
    assert_eq!(
        select_tools(&["b", "a", "b", "c"], &["c", "b", "a", "a"]),
        ["a", "b", "c"]
    );
    assert_eq!(select_tools(&[], &["a"]), Vec::<String>::new());
    assert_eq!(select_tools(&["a"], &[]), Vec::<String>::new());
}

#[test]
fn only_get_runs_every_other_method_is_a_proposal() {
    let all = [Method::Get, Method::Post, Method::Put, Method::Patch, Method::Delete];
    for method in all {
        let expected = if method == Method::Get {
            Route::Run
        } else {
            Route::Propose
        };
        assert_eq!(route(method), expected, "{method:?}");
    }
}

const STARTS: [i64; 5] = [0, 1, 1_700_000_000, -86_400, -5];

#[test]
fn a_proposal_expires_exactly_after_the_ttl() {
    assert_eq!(PROPOSAL_TTL_SECS, 86_400);
    for created in STARTS {
        let p = Proposal::new(created);
        assert_eq!(p.state_at(created - 1), State::Pending, "{created}");
        assert_eq!(p.state_at(created), State::Pending, "{created}");
        assert_eq!(p.state_at(created + PROPOSAL_TTL_SECS - 1), State::Pending, "{created}");
        assert_eq!(p.state_at(created + PROPOSAL_TTL_SECS), State::Expired, "{created}");
        assert_eq!(p.state_at(created + PROPOSAL_TTL_SECS + 1), State::Expired, "{created}");
        assert_eq!(p.state_at(i64::MAX), State::Expired, "{created}");
    }
}

#[test]
fn times_near_the_limits_do_not_overflow() {
    let late = Proposal::new(i64::MAX - 1);
    assert_eq!(late.state_at(i64::MAX), State::Pending);
    assert_eq!(late.state_at(i64::MIN), State::Pending);
    let mut late = late;
    assert_eq!(late.confirm(i64::MAX), Ok(()));
    let early = Proposal::new(i64::MIN);
    assert_eq!(early.state_at(i64::MIN + PROPOSAL_TTL_SECS - 1), State::Pending);
    assert_eq!(early.state_at(i64::MIN + PROPOSAL_TTL_SECS), State::Expired);
}

#[test]
fn confirm_and_reject_work_up_to_the_last_second() {
    for created in STARTS {
        for at in [created, created + 1, created + PROPOSAL_TTL_SECS - 1] {
            let mut p = Proposal::new(created);
            assert_eq!(p.confirm(at), Ok(()), "{created} {at}");
            assert_eq!(p.state_at(at), State::Confirmed);
            let mut p = Proposal::new(created);
            assert_eq!(p.reject(at), Ok(()), "{created} {at}");
            assert_eq!(p.state_at(at), State::Rejected);
        }
    }
}

#[test]
fn confirm_and_reject_fail_from_the_ttl_on() {
    for created in STARTS {
        for at in [created + PROPOSAL_TTL_SECS, created + PROPOSAL_TTL_SECS + 1] {
            let mut p = Proposal::new(created);
            assert_eq!(p.confirm(at), Err(ProposalError::Expired), "{created} {at}");
            assert_eq!(p.state_at(created), State::Expired, "a refused confirm expires it");
            let mut p = Proposal::new(created);
            assert_eq!(p.reject(at), Err(ProposalError::Expired), "{created} {at}");
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Act {
    Confirm,
    Reject,
}

fn act(p: &mut Proposal, a: Act, now: i64) -> Result<(), ProposalError> {
    match a {
        Act::Confirm => p.confirm(now),
        Act::Reject => p.reject(now),
    }
}

/// A proposal created at 0 brought into `state`, read at `now`.
fn in_state(state: State) -> (Proposal, i64) {
    let mut p = Proposal::new(0);
    match state {
        State::Pending => (p, 10),
        State::Expired => (p, PROPOSAL_TTL_SECS),
        State::Confirmed => {
            assert_eq!(p.confirm(5), Ok(()));
            (p, 10)
        }
        State::Rejected => {
            assert_eq!(p.reject(5), Ok(()));
            (p, 10)
        }
    }
}

#[test]
fn every_state_and_action_has_one_outcome() {
    use State::{Confirmed, Expired, Pending, Rejected};
    let table = [
        (Pending, Act::Confirm, Ok(()), Confirmed),
        (Pending, Act::Reject, Ok(()), Rejected),
        (Expired, Act::Confirm, Err(ProposalError::Expired), Expired),
        (Expired, Act::Reject, Err(ProposalError::Expired), Expired),
        (Confirmed, Act::Confirm, Err(ProposalError::AlreadyDone), Confirmed),
        (Confirmed, Act::Reject, Err(ProposalError::AlreadyDone), Confirmed),
        (Rejected, Act::Confirm, Err(ProposalError::AlreadyDone), Rejected),
        (Rejected, Act::Reject, Err(ProposalError::AlreadyDone), Rejected),
    ];
    for (from, a, result, to) in table {
        let (mut p, now) = in_state(from);
        assert_eq!(p.state_at(now), from);
        assert_eq!(act(&mut p, a, now), result, "{from:?} {a:?}");
        assert_eq!(p.state_at(now), to, "{from:?} {a:?}");
        assert!(act(&mut p, a, now).is_err(), "{from:?} {a:?}: never twice");
    }
}

#[test]
fn a_finished_proposal_stays_finished_and_is_never_expired() {
    for (done, a) in [(State::Confirmed, Act::Confirm), (State::Rejected, Act::Reject)] {
        let (mut p, _) = in_state(done);
        for later in [PROPOSAL_TTL_SECS - 1, PROPOSAL_TTL_SECS, i64::MAX] {
            assert_eq!(p.state_at(later), done, "{done:?} at {later}");
            for other in [Act::Confirm, Act::Reject] {
                assert_eq!(act(&mut p, other, later), Err(ProposalError::AlreadyDone), "{a:?}");
            }
        }
    }
}

#[test]
fn disclosure_follows_the_clearance_and_v4_is_never_shown() {
    for cleared in InformationClass::ALL {
        for data in InformationClass::ALL {
            let full = data <= cleared && data != InformationClass::V4;
            let expected = if full { Disclosure::Full } else { Disclosure::CountsOnly };
            assert_eq!(disclosure(cleared, data), expected, "cleared {cleared:?} data {data:?}");
        }
    }
    assert_eq!(disclosure(InformationClass::V3, InformationClass::V3), Disclosure::Full);
    assert_eq!(
        disclosure(InformationClass::V4, InformationClass::V4),
        Disclosure::CountsOnly
    );
}

#[test]
fn a_whole_mention_of_the_name_is_a_request() {
    let yes = [
        "@claude",
        "@claude hilf mir",
        "Hallo @claude",
        "@Claude",
        "@CLAUDE.",
        "(@claude)",
        "@claude,",
        "@claude\nZeile",
        "x@@claude",
        "–@claude",
        "@claude🙂",
        "@claude?",
        "mail@claude und @claude",
        "@claudette, @claude",
        "@claude-bot @claude",
    ];
    for text in yes {
        assert!(mentions_agent(text, "claude"), "{text:?}");
        assert!(mentions_agent(text, "Claude"), "{text:?} (name case)");
    }
}

#[test]
fn a_mention_inside_a_word_or_of_a_longer_name_is_not() {
    let no = [
        "",
        "claude",
        "@ claude",
        "@claud",
        "@claudette",
        "@claude_x",
        "@claude2",
        "@claude-bot",
        "mail@claude",
        "x_@claude",
        "1@claude",
        "ü@claude",
        "@claudeä",
        "＠claude",
    ];
    for text in no {
        assert!(!mentions_agent(text, "claude"), "{text:?}");
    }
    for text in ["@", "@ x", "Hallo", ""] {
        assert!(!mentions_agent(text, ""), "empty name never matches {text:?}");
    }
}

#[test]
fn unicode_names_are_mentioned_case_insensitively() {
    for text in ["@Büchereibot", "Hi @büchereibot!", "@BÜCHEREIBOT", "(@büchereiBot)"] {
        assert!(mentions_agent(text, "Büchereibot"), "{text:?}");
    }
    for text in ["@Büchereibotä", "ä@Büchereibot", "@Bucheribot", "@Büchereibot_2"] {
        assert!(!mentions_agent(text, "Büchereibot"), "{text:?}");
    }
}

#[test]
fn every_valid_name_is_mentioned_by_itself() {
    for name in ["a", "bot-2", "Agent_X", "Büchereibot", "ü", &"z".repeat(MAX_NAME_CHARS)] {
        let checked = check_name(name).expect(name);
        assert!(mentions_agent(&format!("@{checked}"), &checked), "{name}");
        assert!(
            mentions_agent(&format!("bitte @{} ", checked.to_uppercase()), &checked),
            "{name}"
        );
        assert!(!mentions_agent(&format!("@{checked}x"), &checked), "{name}");
    }
}

#[test]
fn a_name_is_trimmed_and_between_one_and_thirty_two_characters() {
    assert_eq!(check_name("  claude \n"), Ok("claude".to_owned()));
    assert_eq!(check_name("Bot_2-x"), Ok("Bot_2-x".to_owned()));
    assert_eq!(check_name(""), Err(NameError::Empty));
    assert_eq!(check_name(" \t\n"), Err(NameError::Empty));
    let longest = "ä".repeat(MAX_NAME_CHARS);
    assert_eq!(check_name(&longest), Ok(longest.clone()), "characters, not bytes");
    assert_eq!(check_name(&format!("  {longest}  ")), Ok(longest.clone()));
    let too_long = format!("{longest}x");
    assert_eq!(check_name(&too_long), Err(NameError::TooLong(MAX_NAME_CHARS + 1)));
    assert_eq!(MAX_NAME_CHARS, 32);
}

#[test]
fn a_name_holds_only_letters_digits_underscore_and_dash() {
    let bad = [
        ("a b", ' '),
        ("a.b", '.'),
        ("a@b", '@'),
        ("@a", '@'),
        ("a/b", '/'),
        ("a\tb", '\t'),
        ("bot🙂", '🙂'),
        ("a+b", '+'),
        ("x<y", '<'),
        ("a\u{200b}b", '\u{200b}'),
    ];
    for (name, c) in bad {
        assert_eq!(check_name(name), Err(NameError::InvalidChar(c)), "{name:?}");
    }
    for good in ["a", "Z", "9", "_", "-", "Ärger", "élan", "a_b-c9"] {
        assert_eq!(check_name(good), Ok(good.to_owned()), "{good:?}");
    }
}
