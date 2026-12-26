//! The proposal cards of the chat (CHT-09.4, slice 5, `okf/architecture/
//! ai-agent-proposals.md`): the stored state of a proposal, the state a
//! person sees at a given time, and what a card offers. Pure rules: no
//! framework, no database, no clock (unix seconds are arguments).

use crate::rules::{Proposal, State};

/// At most this many proposals of one asker wait at once.
pub const MAX_PENDING: i64 = 20;

/// Decided or expired cards stay in the list this long (seconds): 7 days.
pub const LISTED_FOR_SECS: i64 = 7 * 86_400;

/// The state as the table stores it. Expiry is never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// Waits for a decision.
    Pending,
    /// Confirmed, and the command ran without an error.
    Confirmed,
    /// Confirmed, and the command refused or failed; never retried.
    Failed,
    /// Rejected by a person.
    Rejected,
}

impl Stored {
    /// The text of the table column.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
        }
    }

    /// The state of a column text, or `None` for any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Pending, Self::Confirmed, Self::Failed, Self::Rejected]
            .into_iter()
            .find(|state| state.as_str() == text)
    }
}

/// The state of a card at `now`, as a person sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Waits for a decision.
    Pending,
    /// Ran.
    Confirmed,
    /// Ran and failed.
    Failed,
    /// Rejected.
    Rejected,
    /// Not decided within 24 hours.
    Expired,
}

impl Shown {
    /// The text the page and the commands use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
        }
    }
}

/// The state of a proposal made at `created_at` and stored as `stored`, at
/// `now`: a pending one is expired after 24 hours.
#[must_use]
pub fn shown(stored: Stored, created_at: i64, now: i64) -> Shown {
    match stored {
        Stored::Pending => match Proposal::new(created_at).state_at(now) {
            State::Expired => Shown::Expired,
            _ => Shown::Pending,
        },
        Stored::Confirmed => Shown::Confirmed,
        Stored::Failed => Shown::Failed,
        Stored::Rejected => Shown::Rejected,
    }
}

/// The oldest `created_at` of a pending proposal that can still be decided
/// at `now` (the claiming `UPDATE` compares against it).
#[must_use]
pub fn oldest_decidable(now: i64) -> i64 {
    now.saturating_sub(crate::rules::PROPOSAL_TTL_SECS - 1)
}

/// Whether a card is still listed at `now`: pending ones always (until
/// they expire), decided and expired ones for [`LISTED_FOR_SECS`].
#[must_use]
pub fn listed(created_at: i64, now: i64) -> bool {
    now.saturating_sub(created_at) < LISTED_FOR_SECS
}

/// Whether the card offers the buttons to this person: it waits, and the
/// person may run the command.
#[must_use]
pub fn offers_decision(state: Shown, may_run: bool) -> bool {
    state == Shown::Pending && may_run
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
