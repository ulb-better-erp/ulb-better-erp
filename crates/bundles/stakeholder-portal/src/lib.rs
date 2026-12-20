//! Bundle `stakeholder-portal` (#75, slice #76; STK-01, STK-02, STK-04,
//! STK-05): the slim page of stakeholders and product owners. It lists the
//! requirements an account submitted or is named on, each with the stage
//! of its sections in plain words and where to see it, and never a
//! ticket, a board or a work item (`okf/architecture/requirements.md`).
//!
//! The rules here are free of the web framework: why a requirement is on
//! an account's page, and how many are.

#[cfg(test)]
mod lib_tests;

/// The bundle's key.
pub const KEY: &str = "stakeholder-portal";

/// Most requirements the page lists, newest change first [V]: one
/// person's own requirements, not a backlog.
pub const MAX_LISTED: usize = 100;

/// Why a requirement is on an account's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// The account submitted it through an intake (ANF-11).
    Submitted,
    /// A writer named the account its stakeholder (STK-02).
    Stakeholder,
    /// A writer named the account its product owner (STK-05).
    ProductOwner,
}

impl Why {
    /// The plain German text the page shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Submitted => "Von Ihnen eingereicht",
            Self::Stakeholder => "Sie sind Stakeholder",
            Self::ProductOwner => "Sie sind Product Owner",
        }
    }
}

/// Every reason that puts a requirement on the page, in order; empty when
/// none does, and then the page leaves it out.
#[must_use]
pub fn reasons(submitted: bool, stakeholder: bool, product_owner: bool) -> Vec<Why> {
    [
        (submitted, Why::Submitted),
        (stakeholder, Why::Stakeholder),
        (product_owner, Why::ProductOwner),
    ]
    .into_iter()
    .filter_map(|(holds, why)| holds.then_some(why))
    .collect()
}
