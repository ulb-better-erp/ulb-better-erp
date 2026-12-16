//! The five phases of service engineering (SVC-01, handbook of service
//! engineering) and the status of the core data set that follows from them.
//!
//! A decision point lies between each two phases: point 1 after phase 1
//! (idea) up to point 4 after phase 4 (implementation). Each phase has two
//! sub-columns, "in Arbeit" and "bereit" (SVC-03); a draft in "bereit" waits
//! for its decision point. The status of the data set (element 1.13) is "In
//! Vorbereitung" in phases 1 to 4 and "Aktiv" in phase 5, unless the end of
//! the service is announced ("Abgekündigt") or it is out of service ("Außer
//! Betrieb"), which only an operated service can be.

use serde::{Deserialize, Serialize};

/// The last decision point, after phase 4.
pub const LAST_POINT: u8 = 4;

/// A phase of service engineering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Phase 1: find and describe the service idea.
    Idea,
    /// Phase 2: make the idea concrete (requirements analysis).
    Concretise,
    /// Phase 3: design the service (concept, resource planning).
    Design,
    /// Phase 4: implement it (development, test operation, arc42).
    Implement,
    /// Phase 5: operate it.
    Operate,
}

impl Phase {
    /// Every phase in order.
    pub const ALL: [Self; 5] = [
        Self::Idea,
        Self::Concretise,
        Self::Design,
        Self::Implement,
        Self::Operate,
    ];

    /// Its number, 1 to 5.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::Idea => 1,
            Self::Concretise => 2,
            Self::Design => 3,
            Self::Implement => 4,
            Self::Operate => 5,
        }
    }

    /// The German name the pages show.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idea => "Idee",
            Self::Concretise => "Konkretisieren",
            Self::Design => "Konzipieren",
            Self::Implement => "Implementieren",
            Self::Operate => "Betreiben",
        }
    }

    /// The decision point at its end; none after the last phase.
    #[must_use]
    pub const fn decision_point(self) -> Option<u8> {
        match self {
            Self::Operate => None,
            other => Some(other.number()),
        }
    }

    /// The phase after it; none after the last.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Idea => Some(Self::Concretise),
            Self::Concretise => Some(Self::Design),
            Self::Design => Some(Self::Implement),
            Self::Implement => Some(Self::Operate),
            Self::Operate => None,
        }
    }

    /// The phase stored under `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|phase| phase.key() == key)
    }

    /// The key it is stored under.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Idea => "idea",
            Self::Concretise => "concretise",
            Self::Design => "design",
            Self::Implement => "implement",
            Self::Operate => "operate",
        }
    }
}

/// The end of an operated service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Retirement {
    /// The end is announced.
    Announced,
    /// Out of service.
    Retired,
}

impl Retirement {
    /// The retirement stored under `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "announced" => Some(Self::Announced),
            "retired" => Some(Self::Retired),
            _ => None,
        }
    }

    /// The key it is stored under.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Announced => "announced",
            Self::Retired => "retired",
        }
    }
}

/// The status values of element 1.13, in the data set's words.
pub const STATUSES: [&str; 4] = ["In Vorbereitung", "Aktiv", "Abgekündigt", "Außer Betrieb"];

/// The status of a service in `phase` with `retirement`.
///
/// # Errors
///
/// A retirement of a service that is not operated yet.
pub fn status(phase: Phase, retirement: Option<Retirement>) -> Result<&'static str, String> {
    match (phase, retirement) {
        (Phase::Operate, None) => Ok(STATUSES[1]),
        (Phase::Operate, Some(Retirement::Announced)) => Ok(STATUSES[2]),
        (Phase::Operate, Some(Retirement::Retired)) => Ok(STATUSES[3]),
        (_, None) => Ok(STATUSES[0]),
        (other, Some(_)) => Err(format!(
            "only an operated service ends; this one is in phase {}",
            other.label()
        )),
    }
}

/// The sub-column of a draft in its phase (SVC-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// "in Arbeit": the phase's work is going on.
    Working,
    /// "bereit": the draft waits for its decision point.
    Ready,
}

impl Step {
    /// Both sub-columns in order.
    pub const ALL: [Self; 2] = [Self::Working, Self::Ready];

    /// The German name the board shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Working => "in Arbeit",
            Self::Ready => "bereit",
        }
    }

    /// The key it is stored under.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Ready => "ready",
        }
    }

    /// The step stored under `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.key() == key)
    }
}

/// The decision point a draft in `phase` and `step` raises when it is
/// marked ready (SVC-03). Whether its fields are filled is the data set's
/// check (`crate::data_set::missing`).
///
/// # Errors
///
/// A draft in the last phase (no decision point ahead) or one that is
/// ready already.
pub fn ready_point(phase: Phase, step: Step) -> Result<u8, String> {
    let point = phase
        .decision_point()
        .ok_or_else(|| format!("phase {} has no decision point ahead", phase.label()))?;
    match step {
        Step::Working => Ok(point),
        Step::Ready => Err(format!("the draft waits for decision point {point} already")),
    }
}

/// Where an approved draft goes (SVC-04): the next phase, back to work.
///
/// # Errors
///
/// A draft that is not ready, or in the last phase.
pub fn after_approval(phase: Phase, step: Step) -> Result<(Phase, Step), String> {
    if step != Step::Ready {
        return Err("only a draft in \"bereit\" passes its decision point".to_owned());
    }
    let next = phase
        .next()
        .ok_or_else(|| format!("phase {} has no decision point ahead", phase.label()))?;
    Ok((next, Step::Working))
}
