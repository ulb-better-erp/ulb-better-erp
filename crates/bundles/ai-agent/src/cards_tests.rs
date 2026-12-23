//! The proposal cards' pure rules (CHT-09.4).

use super::*;
use crate::rules::PROPOSAL_TTL_SECS;

#[test]
fn a_stored_state_has_one_text_and_reads_back() {
    for state in [Stored::Pending, Stored::Confirmed, Stored::Failed, Stored::Rejected] {
        assert_eq!(Stored::parse(state.as_str()), Some(state));
    }
    assert_eq!(Stored::Pending.as_str(), "pending");
    assert_eq!(Stored::Failed.as_str(), "failed");
    assert_eq!(Stored::parse("expired"), None);
    assert_eq!(Stored::parse(""), None);
}

#[test]
fn a_pending_proposal_expires_after_twenty_four_hours_and_only_then() {
    let made = 1_000;
    assert_eq!(shown(Stored::Pending, made, made), Shown::Pending);
    assert_eq!(
        shown(Stored::Pending, made, made + PROPOSAL_TTL_SECS - 1),
        Shown::Pending
    );
    assert_eq!(shown(Stored::Pending, made, made + PROPOSAL_TTL_SECS), Shown::Expired);
    assert_eq!(
        shown(Stored::Pending, made, made + 10 * PROPOSAL_TTL_SECS),
        Shown::Expired
    );
}

#[test]
fn a_decided_proposal_keeps_its_state_for_ever() {
    let far = 10 * PROPOSAL_TTL_SECS;
    assert_eq!(shown(Stored::Confirmed, 0, far), Shown::Confirmed);
    assert_eq!(shown(Stored::Failed, 0, far), Shown::Failed);
    assert_eq!(shown(Stored::Rejected, 0, far), Shown::Rejected);
    assert_eq!(shown(Stored::Confirmed, 0, 0), Shown::Confirmed);
}

#[test]
fn every_shown_state_has_its_own_text() {
    let texts = [
        Shown::Pending,
        Shown::Confirmed,
        Shown::Failed,
        Shown::Rejected,
        Shown::Expired,
    ]
    .map(Shown::as_str);
    assert_eq!(texts, ["pending", "confirmed", "failed", "rejected", "expired"]);
}

#[test]
fn the_oldest_decidable_proposal_is_the_last_one_not_yet_expired() {
    let now = 500_000;
    let oldest = oldest_decidable(now);
    assert_eq!(shown(Stored::Pending, oldest, now), Shown::Pending);
    assert_eq!(shown(Stored::Pending, oldest - 1, now), Shown::Expired);
    assert_eq!(oldest_decidable(i64::MIN), i64::MIN);
}

#[test]
fn a_card_is_listed_for_seven_days() {
    let now = 10 * 86_400;
    assert!(listed(now, now));
    assert!(listed(now - LISTED_FOR_SECS + 1, now));
    assert!(!listed(now - LISTED_FOR_SECS, now));
    assert!(!listed(0, now));
}

#[test]
fn only_a_waiting_card_offers_buttons_and_only_to_one_who_may_run_the_command() {
    assert!(offers_decision(Shown::Pending, true));
    assert!(!offers_decision(Shown::Pending, false));
    for state in [Shown::Confirmed, Shown::Failed, Shown::Rejected, Shown::Expired] {
        assert!(!offers_decision(state, true));
    }
}

#[test]
fn decided_cards_are_listed_for_exactly_seven_days() {
    assert_eq!(LISTED_FOR_SECS, 604_800);
    let now = 10_000_000;
    assert!(listed(now - 604_799, now));
    assert!(!listed(now - 604_800, now));
}
