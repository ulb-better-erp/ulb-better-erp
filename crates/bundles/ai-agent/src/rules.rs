//! The agent's pure rules (CHT-09): which tools it gets, which commands
//! run and which become proposals, the proposal lifecycle, what data a
//! provider may see, the `@` mention and the agent's name. No framework,
//! no database, no clock: time is a unix-seconds argument.

use std::collections::BTreeSet;

use ulb_core::InformationClass;

/// How long a proposal waits for a confirmation: 24 hours.
pub const PROPOSAL_TTL_SECS: i64 = 86_400;

/// The tools offered for one request: the commands of the admin's
/// allow-list that the asking person may run, sorted and without
/// duplicates.
#[must_use]
pub fn select_tools(allow_list: &[&str], permitted: &[&str]) -> Vec<String> {
    let allowed: BTreeSet<&str> = allow_list.iter().copied().collect();
    permitted
        .iter()
        .copied()
        .filter(|name| allowed.contains(name))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The HTTP method of a registry command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Reads.
    Get,
    /// Creates.
    Post,
    /// Replaces.
    Put,
    /// Changes.
    Patch,
    /// Deletes.
    Delete,
}

/// What the agent does with a tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Runs it directly, with the asking person's rights.
    Run,
    /// Turns it into a proposal a person confirms.
    Propose,
}

/// Only reading commands run directly; every other one is a proposal.
#[must_use]
pub fn route(method: Method) -> Route {
    match method {
        Method::Get => Route::Run,
        Method::Post | Method::Put | Method::Patch | Method::Delete => Route::Propose,
    }
}

/// Where a proposal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waits for a confirmation or a rejection.
    Pending,
    /// Confirmed; the command ran once.
    Confirmed,
    /// Rejected by a person.
    Rejected,
    /// Not answered within [`PROPOSAL_TTL_SECS`].
    Expired,
}

/// Why a confirmation or rejection is refused (German, as every text a
/// person sees).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProposalError {
    /// The proposal waited too long.
    #[error("Der Vorschlag ist abgelaufen.")]
    Expired,
    /// Already confirmed or rejected.
    #[error("Der Vorschlag wurde schon bestätigt oder abgelehnt.")]
    AlreadyDone,
}

/// A proposal of a writing command, as a card in the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    created_at: i64,
    state: State,
}

impl Proposal {
    /// A pending proposal made at `created_at` (unix seconds).
    #[must_use]
    pub fn new(created_at: i64) -> Self {
        Self {
            created_at,
            state: State::Pending,
        }
    }

    /// The state at `now`: a pending proposal is expired from
    /// `created_at + PROPOSAL_TTL_SECS` on; the other states stay.
    #[must_use]
    pub fn state_at(&self, now: i64) -> State {
        let expires = self.created_at.checked_add(PROPOSAL_TTL_SECS);
        if self.state == State::Pending && expires.is_some_and(|at| now >= at) {
            State::Expired
        } else {
            self.state
        }
    }

    /// Confirms a pending, unexpired proposal, at most once.
    ///
    /// # Errors
    ///
    /// [`ProposalError::Expired`] or [`ProposalError::AlreadyDone`].
    pub fn confirm(&mut self, now: i64) -> Result<(), ProposalError> {
        self.settle(now, State::Confirmed)
    }

    /// Rejects a pending, unexpired proposal.
    ///
    /// # Errors
    ///
    /// [`ProposalError::Expired`] or [`ProposalError::AlreadyDone`].
    pub fn reject(&mut self, now: i64) -> Result<(), ProposalError> {
        self.settle(now, State::Rejected)
    }

    /// Moves a pending proposal to `to`; an expired one stays expired for good.
    fn settle(&mut self, now: i64, to: State) -> Result<(), ProposalError> {
        match self.state_at(now) {
            State::Pending => {
                self.state = to;
                Ok(())
            }
            State::Expired => {
                self.state = State::Expired;
                Err(ProposalError::Expired)
            }
            State::Confirmed | State::Rejected => Err(ProposalError::AlreadyDone),
        }
    }
}

/// How much of a tool's result goes to the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disclosure {
    /// The data itself.
    Full,
    /// Only counts and field names.
    CountsOnly,
}

/// Data goes to the provider only up to the class its connection is
/// cleared for, and V4 data never.
#[must_use]
pub fn disclosure(provider_cleared: InformationClass, data_class: InformationClass) -> Disclosure {
    if data_class <= provider_cleared && data_class < InformationClass::V4 {
        Disclosure::Full
    } else {
        Disclosure::CountsOnly
    }
}

/// Whether the agent answers a message: it is on, the message is a
/// person's (an agent message never starts an answer) and mentions it.
#[must_use]
pub fn answers(enabled: bool, name: &str, body: &str, by_agent: bool) -> bool {
    enabled && !by_agent && mentions_agent(body, name)
}

/// Whether `text` mentions the agent as `@name` (case-insensitive), as a
/// whole mention: not preceded by a letter, digit or `_`, not followed by
/// a letter, digit, `_` or `-`. An empty name never matches.
#[must_use]
pub fn mentions_agent(text: &str, name: &str) -> bool {
    let wanted = name.to_lowercase();
    let length = name.chars().count();
    if length == 0 {
        return false;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).filter(|&at| chars[at] == '@').any(|at| {
        let before_ok = at == 0 || !word(chars[at - 1]);
        let end = at + 1 + length;
        before_ok
            && end <= chars.len()
            && chars[at + 1..end].iter().collect::<String>().to_lowercase() == wanted
            && chars.get(end).is_none_or(|&c| !word(c) && c != '-')
    })
}

/// Most characters of the agent's name.
pub const MAX_NAME_CHARS: usize = 32;

/// Why an agent name is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// Only white space.
    #[error("Der Name ist leer.")]
    Empty,
    /// More than [`MAX_NAME_CHARS`] characters.
    #[error("Der Name hat {0} Zeichen, höchstens {MAX_NAME_CHARS} sind erlaubt.")]
    TooLong(usize),
    /// A character other than a letter, digit, `_` or `-`.
    #[error("„{0}“ ist im Namen nicht erlaubt.")]
    InvalidChar(char),
}

/// The agent's name, trimmed: 1 to [`MAX_NAME_CHARS`] letters, digits,
/// `_` or `-`.
///
/// # Errors
///
/// [`NameError::Empty`], [`NameError::TooLong`] or
/// [`NameError::InvalidChar`] (the first offending character).
pub fn check_name(name: &str) -> Result<String, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    let length = name.chars().count();
    if length > MAX_NAME_CHARS {
        return Err(NameError::TooLong(length));
    }
    match name.chars().find(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-'))) {
        Some(bad) => Err(NameError::InvalidChar(bad)),
        None => Ok(name.to_owned()),
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "answers_tests.rs"]
mod answers_tests;
