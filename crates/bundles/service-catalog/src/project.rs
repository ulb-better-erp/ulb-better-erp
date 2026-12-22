//! The project of a service draft and what its next decision point still
//! needs (SLC-09.5 to SLC-09.8, `okf/requirements/slc/SLC-09.md`).
//!
//! * **Project:** from phase 2 on a draft links one space, whose board
//!   follows it; a space carries one draft at most.
//! * **What is missing:** per decision point the mandatory fields of the
//!   data set, the user stories (requirements in the project's space, from
//!   decision point 2) and a prototype (a design linked to one of them,
//!   from decision point 3), each with the role that delivers it [V].

use serde::Serialize;

use crate::parties::Role;
use crate::phase::Phase;

/// Whether a draft in `phase` may link a project: from phase 2 on.
#[must_use]
pub fn may_link(phase: Phase) -> bool {
    phase >= Phase::Concretise
}

/// What a decision point needs besides the data set's fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// At least one requirement in the project's space.
    UserStories,
    /// At least one design linked to a requirement of the project's space.
    Prototype,
}

impl Evidence {
    /// The decision point from which it is needed.
    #[must_use]
    pub const fn from_point(self) -> u8 {
        match self {
            Self::UserStories => 2,
            Self::Prototype => 3,
        }
    }

    /// Who delivers it [V].
    #[must_use]
    pub const fn delivered_by(self) -> Role {
        match self {
            Self::UserStories => Role::ProductOwner,
            Self::Prototype => Role::ProjectLead,
        }
    }

    /// Its key, also the key of the count a bundle keeps for a space.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::UserStories => "user_stories",
            Self::Prototype => "prototype",
        }
    }

    /// The German name the pages show.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UserStories => "User Stories",
            Self::Prototype => "Prototyp",
        }
    }
}

/// Who delivers the data set's mandatory fields [V].
pub const FIELDS_BY: Role = Role::ProductOwner;

/// The evidence decision point `point` needs, in order.
#[must_use]
pub fn evidence_for(point: u8) -> Vec<Evidence> {
    [Evidence::UserStories, Evidence::Prototype]
        .into_iter()
        .filter(|evidence| point >= evidence.from_point())
        .collect()
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
