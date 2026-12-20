//! The chain of a requirement (#73; ANF-02, ANF-03): a section links work
//! items, a work item's merge requests and environments come from GitLab,
//! and each section has one stage in plain text derived from them.
//!
//! A step taken by hand counts like an automatic one (ANF-03): a work item
//! moved on the board has started, one closed by hand is live, whatever
//! GitLab's merge requests say.

use serde::Serialize;

/// Most work items one section links [V]: a section is a few stories, not
/// a backlog.
pub const MAX_ITEMS_PER_SECTION: usize = 20;

/// Where a section stands, in the order a requirement moves through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Not released yet.
    Submitted,
    /// Released, nothing started.
    Released,
    /// A work item has a merge request or was moved by hand.
    InProgress,
    /// A merge request runs on a review app or is merged.
    OnTest,
    /// Merged while the project runs a production environment, or closed.
    Live,
}

impl Stage {
    /// The plain German text a stakeholder reads (STK-04).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Submitted => "Eingereicht",
            Self::Released => "Freigegeben",
            Self::InProgress => "In Umsetzung",
            Self::OnTest => "Auf Test",
            Self::Live => "Live",
        }
    }

    /// The stage stored as `as_str`, or `None` for an unknown text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        ALL.into_iter().find(|stage| stage.as_str() == text)
    }

    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Released => "released",
            Self::InProgress => "in_progress",
            Self::OnTest => "on_test",
            Self::Live => "live",
        }
    }
}

/// Every stage, in order.
pub const ALL: [Stage; 5] = [
    Stage::Submitted,
    Stage::Released,
    Stage::InProgress,
    Stage::OnTest,
    Stage::Live,
];

/// A merge request of a work item as the stage needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Request {
    /// GitLab merged it.
    pub merged: bool,
    /// Its review app is among the project's available environments.
    pub review_app: bool,
}

/// What a work item has reached, by hand or in GitLab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    /// The issue is closed (by hand or by a merge).
    pub closed: bool,
    /// Someone moved it on the board.
    pub moved: bool,
    /// Its merge requests.
    pub requests: Vec<Request>,
    /// Its project runs an available environment of tier `production`.
    pub production: bool,
}

/// The stage one work item has reached.
#[must_use]
pub fn item_stage(item: &Item) -> Stage {
    let merged = item.requests.iter().any(|request| request.merged);
    if item.closed || (merged && item.production) {
        Stage::Live
    } else if merged || item.requests.iter().any(|request| request.review_app) {
        Stage::OnTest
    } else if item.moved || !item.requests.is_empty() {
        Stage::InProgress
    } else {
        Stage::Released
    }
}

/// The stage of a section with the stages of its work items: not released
/// is submitted, whatever was built; else the least advanced work item,
/// except that one started item makes the section in progress.
#[must_use]
pub fn section_stage(released: bool, items: &[Stage]) -> Stage {
    if !released {
        return Stage::Submitted;
    }
    let least = items.iter().copied().min().unwrap_or(Stage::Released);
    let started = items.iter().any(|stage| *stage > Stage::Released);
    if started { least.max(Stage::InProgress) } else { least }
}

/// What a stakeholder reads instead of a stage that would be a guess
/// (STK-04).
pub const INCOMPLETE: &str = "Stand unvollständig";

/// Whether a section's chain is broken (#289): the requirement is released
/// and other sections are under way, but this one links no work item, so
/// its "Freigegeben" would hide work that may long be done.
#[must_use]
pub fn incomplete(released: bool, linked: usize, others_started: bool) -> bool {
    released && linked == 0 && others_started
}

/// The feedback a stakeholder gets when section `key` of requirement
/// `title` reaches `stage`.
#[must_use]
pub fn feedback(title: &str, key: &str, heading: &str, stage: Stage) -> String {
    let name = if heading.trim().is_empty() {
        format!("Abschnitt {key}")
    } else {
        format!("Abschnitt {key} „{}“", heading.trim())
    };
    format!("{title}: {name} ist jetzt {}.", stage.label())
}

/// An environment of a linked work item, as [`place`] needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    /// Its name, such as `review/teil-1`.
    pub name: &'a str,
    /// Where it runs; an environment without one is nowhere to look.
    pub url: Option<&'a str>,
    /// GitLab reports it available.
    pub available: bool,
    /// Its tier is `production`.
    pub production: bool,
    /// It is the review app of a merge request that is still open.
    pub open_review_app: bool,
    /// The stage of its work item.
    pub item: Stage,
}

/// Where a stakeholder looks at a section in `stage` (STK-01): on test,
/// the review app of an open merge request of a work item on test, else
/// another available environment of such a work item that is not
/// production; live, a production environment of a live work item; before
/// that, nowhere. Only available environments with an address count.
#[must_use]
pub fn place<'a>(stage: Stage, places: &[Place<'a>]) -> Option<(&'a str, &'a str)> {
    let candidates = || {
        places
            .iter()
            .filter(move |place| place.available && place.item == stage)
            .filter_map(|place| place.url.map(|url| (place, url)))
    };
    let pick = |wanted: &dyn Fn(&Place<'a>) -> bool| {
        candidates()
            .find(|(place, _)| wanted(place))
            .map(|(place, url)| (place.name, url))
    };
    match stage {
        Stage::OnTest => pick(&|place| place.open_review_app).or_else(|| pick(&|place| !place.production)),
        Stage::Live => pick(&|place| place.production),
        Stage::Submitted | Stage::Released | Stage::InProgress => None,
    }
}

#[cfg(test)]
#[path = "chain_tests.rs"]
mod tests;
