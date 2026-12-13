//! Spaces (Räume, #10, BRD-05, CHT-08, GRD-06): the place where a team
//! works, with board, wiki, files and chat (`okf/architecture/spaces.md`).
//!
//! * A space belongs to exactly one team (a unit whose level owns
//!   services, GRD-11); a team has one space; its services are sections
//!   inside it (open point R1).
//! * A space carries an information class. Zone N holds V1 and V2 spaces,
//!   zone V3 also V3 spaces; V4 nowhere. The class is raised, never lowered.
//! * Bundles fill the slots board, wiki, files and chat; a slot shows only
//!   while its bundle is on for the instance and the space.
//!
//! The application stores the rows; these pure functions decide.

use std::fmt;
use std::str::FromStr;

use crate::class::{InformationClass, Zone};

/// The longest name of a space or section, in characters.
pub const MAX_NAME_CHARS: usize = 100;

/// A place in a space that one bundle fills, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// The board (BRD).
    Board,
    /// The cards of the team's work items (WI-01).
    Items,
    /// The ticket desk of the space (TKT).
    Desk,
    /// The wiki of the space (CHT-08).
    Wiki,
    /// The file store (CHT-07).
    Files,
    /// The chat (CHT-01).
    Chat,
}

impl Slot {
    /// Every slot, in display order.
    pub const ALL: [Self; 6] = [
        Self::Board,
        Self::Items,
        Self::Desk,
        Self::Wiki,
        Self::Files,
        Self::Chat,
    ];

    /// The key used in declarations and the client: `board`, `items`,
    /// `desk`, `wiki`, `files`, `chat`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Items => "items",
            Self::Desk => "desk",
            Self::Wiki => "wiki",
            Self::Files => "files",
            Self::Chat => "chat",
        }
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.key())
    }
}

/// A text that is not a slot key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a slot (board, items, desk, wiki, files or chat)")]
pub struct UnknownSlot(pub String);

impl FromStr for Slot {
    type Err = UnknownSlot;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|slot| slot.key() == text)
            .ok_or_else(|| UnknownSlot(text.to_owned()))
    }
}

/// Why a space or section is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpaceError {
    /// The owning unit's level does not own services, so it is no team.
    #[error("a space belongs to a team: the unit's level does not own services")]
    NotATeam,
    /// The team has a space already.
    #[error("the team has a space already")]
    TeamHasSpace,
    /// The deployment's zone does not admit the class.
    #[error("a {class} space is not allowed in zone {zone}")]
    ClassRefused {
        /// The requested class.
        class: InformationClass,
        /// The deployment's zone.
        zone: Zone,
    },
    /// A change would lower the class and expose what is inside.
    #[error("the class of a space is only raised, never lowered ({from} to {to})")]
    ClassLowered {
        /// The current class.
        from: InformationClass,
        /// The requested class.
        to: InformationClass,
    },
    /// The name is empty after trimming.
    #[error("the name is empty")]
    EmptyName,
    /// The name is too long.
    #[error("the name is longer than {0} characters")]
    NameTooLong(usize),
    /// A section of that name exists in the space.
    #[error("the space has a section `{0}` already")]
    DuplicateSection(String),
}

/// Checks the owner of a new space: a team (its level owns services) that
/// has no space yet.
///
/// # Errors
///
/// [`SpaceError::NotATeam`] or [`SpaceError::TeamHasSpace`].
pub const fn check_owner(owns_services: bool, team_has_space: bool) -> Result<(), SpaceError> {
    if !owns_services {
        Err(SpaceError::NotATeam)
    } else if team_has_space {
        Err(SpaceError::TeamHasSpace)
    } else {
        Ok(())
    }
}

/// Checks a class for a new space (`current` is `None`) or a change of
/// class: the zone must admit it, and it never goes down.
///
/// # Errors
///
/// [`SpaceError::ClassRefused`] or [`SpaceError::ClassLowered`].
pub fn check_class(current: Option<InformationClass>, class: InformationClass, zone: Zone) -> Result<(), SpaceError> {
    if !zone.admits(class) {
        return Err(SpaceError::ClassRefused { class, zone });
    }
    match current {
        Some(from) if class < from => Err(SpaceError::ClassLowered { from, to: class }),
        _ => Ok(()),
    }
}

/// The trimmed name of a space or section.
///
/// # Errors
///
/// [`SpaceError::EmptyName`] or [`SpaceError::NameTooLong`].
pub fn check_name(name: &str) -> Result<String, SpaceError> {
    let name = name.trim();
    if name.is_empty() {
        Err(SpaceError::EmptyName)
    } else if name.chars().count() > MAX_NAME_CHARS {
        Err(SpaceError::NameTooLong(MAX_NAME_CHARS))
    } else {
        Ok(name.to_owned())
    }
}

/// The trimmed name of a section, unique in its space regardless of case;
/// `existing` are the names of the space's other sections.
///
/// # Errors
///
/// As [`check_name`], or [`SpaceError::DuplicateSection`].
pub fn check_section_name(name: &str, existing: &[String]) -> Result<String, SpaceError> {
    let name = check_name(name)?;
    if existing.iter().any(|other| other.to_lowercase() == name.to_lowercase()) {
        Err(SpaceError::DuplicateSection(name))
    } else {
        Ok(name)
    }
}

/// A bundle's claim on a slot: its page for a space lives at `path`, which
/// contains `{space_id}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotClaim {
    /// The slot.
    pub slot: Slot,
    /// The bundle that fills it.
    pub bundle: String,
    /// The page of the slot, such as `/board/spaces/{space_id}`.
    pub path: String,
}

/// A slot claim the application refuses (checked by a test over every
/// registered claim).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SlotError {
    /// Two bundles claim one slot.
    #[error("slot `{slot}` is claimed by `{first}` and `{second}`")]
    Taken {
        /// The slot.
        slot: Slot,
        /// The first claimant.
        first: String,
        /// The second claimant.
        second: String,
    },
    /// The claiming bundle is not registered.
    #[error("slot `{slot}`: bundle `{bundle}` is not registered")]
    UnknownBundle {
        /// The slot.
        slot: Slot,
        /// The bundle.
        bundle: String,
    },
    /// The path lacks `{space_id}` or lies outside the bundle's views, so
    /// the bundle's switch would not hide it.
    #[error(
        "slot `{slot}` of `{bundle}`: path `{path}` must contain {{space_id}} and lie under the bundle's views prefix"
    )]
    Path {
        /// The slot.
        slot: Slot,
        /// The bundle.
        bundle: String,
        /// The declared path.
        path: String,
    },
}

/// Checks the slot claims against the registered bundles and their views
/// prefixes, given as (bundle, prefix).
#[must_use]
pub fn check_slots(claims: &[SlotClaim], bundles: &[&str], views: &[(&str, &str)]) -> Vec<SlotError> {
    let mut errors = Vec::new();
    for (index, claim) in claims.iter().enumerate() {
        if let Some(first) = claims[..index].iter().find(|other| other.slot == claim.slot) {
            errors.push(SlotError::Taken {
                slot: claim.slot,
                first: first.bundle.clone(),
                second: claim.bundle.clone(),
            });
            continue;
        }
        if !bundles.contains(&claim.bundle.as_str()) {
            errors.push(SlotError::UnknownBundle {
                slot: claim.slot,
                bundle: claim.bundle.clone(),
            });
            continue;
        }
        let under_views = views.iter().any(|(bundle, prefix)| {
            *bundle == claim.bundle
                && claim
                    .path
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        });
        if !under_views || !claim.path.contains("{space_id}") {
            errors.push(SlotError::Path {
                slot: claim.slot,
                bundle: claim.bundle.clone(),
                path: claim.path.clone(),
            });
        }
    }
    errors
}

/// The slots of space `space` to show, in slot order, each with its link:
/// only slots a bundle fills and whose bundle `is_on` for this space.
#[must_use]
pub fn visible_slots(claims: &[SlotClaim], space: u64, is_on: impl Fn(&str) -> bool) -> Vec<(Slot, String)> {
    Slot::ALL
        .into_iter()
        .filter_map(|slot| {
            claims
                .iter()
                .find(|claim| claim.slot == slot && is_on(&claim.bundle))
                .map(|claim| (slot, claim.path.replace("{space_id}", &space.to_string())))
        })
        .collect()
}

#[cfg(test)]
#[path = "space_tests.rs"]
mod tests;
