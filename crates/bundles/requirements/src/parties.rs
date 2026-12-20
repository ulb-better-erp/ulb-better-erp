//! The parties of a requirement (#76; STK-02, STK-05): accounts a writer
//! names as its stakeholders or its product owner. They read the
//! requirement like its submitter: its sections and stages, never the
//! team's work items.

use std::collections::BTreeSet;

/// Most stakeholders one requirement names [V]: the people it is for, not
/// a mailing list.
pub const MAX_STAKEHOLDERS: usize = 20;

/// How an account takes part in a requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Wants the requirement and follows its stage.
    Stakeholder,
    /// Owns the requirement for the product; one per requirement.
    ProductOwner,
}

impl Role {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stakeholder => "stakeholder",
            Self::ProductOwner => "product_owner",
        }
    }

    /// The role stored as `as_str`, or `None` for an unknown text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Stakeholder, Self::ProductOwner]
            .into_iter()
            .find(|role| role.as_str() == text)
    }

    /// The plain German name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stakeholder => "Stakeholder",
            Self::ProductOwner => "Product Owner",
        }
    }
}

/// The parties a writer names, checked: at most [`MAX_STAKEHOLDERS`]
/// stakeholders, none twice, and only accounts `may_name` admits. An
/// account the writer may not name is refused like an unknown one.
///
/// # Errors
///
/// Every problem, one per entry.
pub fn check(
    stakeholders: &[u64],
    product_owner: Option<u64>,
    may_name: impl Fn(u64) -> bool,
) -> Result<Vec<(u64, Role)>, Vec<String>> {
    let mut problems = Vec::new();
    if stakeholders.len() > MAX_STAKEHOLDERS {
        problems.push(format!("at most {MAX_STAKEHOLDERS} stakeholders"));
    }
    let mut seen = BTreeSet::new();
    for id in stakeholders {
        if !seen.insert(*id) {
            problems.push(format!("account {id} is named twice"));
        }
    }
    let named = stakeholders
        .iter()
        .map(|id| (*id, Role::Stakeholder))
        .chain(product_owner.map(|id| (id, Role::ProductOwner)));
    let parties: Vec<(u64, Role)> = named.collect();
    for (id, _) in &parties {
        if !may_name(*id) {
            problems.push(format!("account {id} is no person you can name"));
        }
    }
    if problems.is_empty() {
        Ok(parties)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
#[path = "parties_tests.rs"]
mod tests;
