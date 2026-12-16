//! Bundle `work-items` (#21, slice #22: WI-01, WI-08, WI-11): a work item
//! first as a card, a click shows its short info, "Groß öffnen" its full
//! page with thread, details, GitLab and files side by side
//! (`okf/architecture/work-items.md`). The work items themselves are
//! GitLab issues kept by the bundle `gitlab-sync`; this crate holds the
//! rules free of the web framework, the glue is `app::bundles::work_items`.

use std::fmt;

pub mod checklists;
pub mod flow;
pub mod links;
pub mod measures;

/// The bundle's key.
pub const KEY: &str = "work-items";

/// Most cards one page of a space shows, newest first.
pub const CARDS: u64 = 100;

/// Most files the full page lists of one work item, newest first.
pub const FILES: u64 = 100;

/// The parts of the full page, in reading order (WI-08): thread, details,
/// GitLab and files side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// The work item's thread in its team's space chat (CHT-04).
    Thread,
    /// Title, state, unit, sync state.
    Details,
    /// The GitLab issue, its merge requests and pipelines.
    GitLab,
    /// The files attached to the work item.
    Files,
    /// Links to other work items (WI-05).
    Links,
    /// The measure across teams the work item is part of (WI-09).
    Measure,
    /// The checklist (WI-04).
    Checklist,
    /// Flow figures and the timeline of events (WI-07).
    History,
}

impl Panel {
    /// Every panel, in reading order.
    pub const ALL: [Self; 8] = [
        Self::Thread,
        Self::Details,
        Self::GitLab,
        Self::Files,
        Self::Links,
        Self::Measure,
        Self::Checklist,
        Self::History,
    ];

    /// The key the page uses: `thread`, `details`, `gitlab`, `files`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Thread => "thread",
            Self::Details => "details",
            Self::GitLab => "gitlab",
            Self::Files => "files",
            Self::Links => "links",
            Self::Measure => "measure",
            Self::Checklist => "checklist",
            Self::History => "history",
        }
    }
}

impl fmt::Display for Panel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.key())
    }
}

/// The German state shown on a card: `erledigt` for GitLab's `closed`,
/// `offen` for anything else (`opened`, or a state GitLab adds later).
#[must_use]
pub fn state_label(state: &str) -> &'static str {
    if state == "closed" { "erledigt" } else { "offen" }
}

/// Why a file cannot be attached to a work item, or its files not listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FilesRefusal {
    /// A work item's files lie in its team's space; the team has none.
    #[error("Das Team dieses Arbeitspakets hat keinen Raum, also keinen Ort für Dateien.")]
    NoSpace,
    /// The bundle `files` is switched off in that space.
    #[error("Dateien sind im Raum dieses Arbeitspakets ausgeschaltet.")]
    FilesOff,
}

impl FilesRefusal {
    /// The HTTP status: `409`, the work item exists but cannot hold files
    /// now; the same on REST and MCP.
    #[must_use]
    pub const fn status(self) -> u16 {
        409
    }
}

/// Where a work item's files go: its team's space if there is one, and
/// only while the bundle `files` is on there.
///
/// # Errors
///
/// [`FilesRefusal::NoSpace`] without a space, [`FilesRefusal::FilesOff`]
/// when the files are switched off in it.
pub const fn files_space(space: Option<u64>, files_on: bool) -> Result<u64, FilesRefusal> {
    match space {
        None => Err(FilesRefusal::NoSpace),
        Some(_) if !files_on => Err(FilesRefusal::FilesOff),
        Some(space) => Ok(space),
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
