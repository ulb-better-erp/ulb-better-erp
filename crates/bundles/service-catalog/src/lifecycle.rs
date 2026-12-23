//! The lifecycle of a service as one frame (SLC-01,
//! `okf/requirements/slc/SLC-01.md`): the eight operating practices, the
//! `FitSM` process of each, and which of them a service offers in its phase.
//!
//! The list is closed: a ninth practice is a requirement change. Each
//! practice is built by its own bundle and registers itself with the
//! platform; these are the rules every registration is checked against.

use serde::Serialize;

use crate::phase::{Phase, Retirement};

/// An operating practice of a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Practice {
    /// SLC-02.
    Changes,
    /// SLC-03.
    Problems,
    /// SLC-05.
    Releases,
    /// SLC-04.
    Status,
    /// SLC-06.
    Contracts,
    /// SLC-07.
    Reviews,
    /// SLC-08.
    Retirement,
    /// KNW-01.
    Knowledge,
}

impl Practice {
    /// Every practice in the order the page shows them.
    pub const ALL: [Self; 8] = [
        Self::Changes,
        Self::Problems,
        Self::Releases,
        Self::Status,
        Self::Contracts,
        Self::Reviews,
        Self::Retirement,
        Self::Knowledge,
    ];

    /// The key a registration names it by.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Problems => "problems",
            Self::Releases => "releases",
            Self::Status => "status",
            Self::Contracts => "contracts",
            Self::Reviews => "reviews",
            Self::Retirement => "retirement",
            Self::Knowledge => "knowledge",
        }
    }

    /// The practice registered under `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|practice| practice.key() == key)
    }

    /// The German name the page shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Changes => "Changes",
            Self::Problems => "Probleme",
            Self::Releases => "Releases",
            Self::Status => "Status und Wartung",
            Self::Contracts => "Verträge",
            Self::Reviews => "Reviews",
            Self::Retirement => "Stilllegung",
            Self::Knowledge => "Wissen",
        }
    }

    /// The `FitSM` process it belongs to, with its abbreviation (SLC-01.21).
    #[must_use]
    pub const fn fitsm(self) -> &'static str {
        match self {
            Self::Changes => "Change Management (CHM)",
            Self::Problems => "Problem Management (PM)",
            Self::Releases => "Release and Deployment Management (RDM)",
            Self::Status => "Service Availability and Continuity Management (SACM)",
            Self::Contracts => "Supplier Relationship Management (SUPPM)",
            Self::Reviews => "Continual Service Improvement (CSI)",
            Self::Retirement => "Service Portfolio Management (SPM)",
            Self::Knowledge => "Incident and Service Request Management (ISRM)",
        }
    }

    /// The phase from which it is offered.
    const fn from(self) -> Phase {
        match self {
            Self::Changes | Self::Releases => Phase::Idea,
            Self::Contracts => Phase::Concretise,
            _ => Phase::Operate,
        }
    }
}

/// What a service offers of a practice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Not in this phase.
    NotOffered,
    /// Records are kept and written.
    Write,
    /// Records are shown, never written: the service is out of service.
    ReadOnly,
}

/// What a service in `phase` with `retirement` offers of `practice`
/// (SLC-01.13 to SLC-01.15): changes and releases from phase 1, contracts
/// from phase 2, every other practice from phase 5; a service out of
/// service shows every practice read only. "Abgekündigt" still writes.
#[must_use]
pub fn offer(practice: Practice, phase: Phase, retirement: Option<Retirement>) -> Access {
    if retirement == Some(Retirement::Retired) {
        Access::ReadOnly
    } else if phase >= practice.from() {
        Access::Write
    } else {
        Access::NotOffered
    }
}

/// Whether a service with `retirement` is out of service: its records are
/// read only, and it takes nothing new.
#[must_use]
pub fn out_of_service(retirement: Option<Retirement>) -> bool {
    retirement == Some(Retirement::Retired)
}

/// A practice as a bundle registers it, reduced to what the rules check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared<'a> {
    pub bundle: &'a str,
    pub key: &'a str,
    /// For a practice that keeps records of its own.
    pub records: Option<DeclaredRecords<'a>>,
}

/// The records of a declared practice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredRecords<'a> {
    pub table: &'a str,
    pub service_column: &'a str,
    /// The artefact prefix, for records that are artefacts of their own.
    pub prefix: Option<&'a str>,
    /// The commands that create or change a record.
    pub writes: &'a [&'a str],
}

/// What the platform knows to check a declaration against.
pub struct Known<'a> {
    pub bundles: &'a [&'a str],
    /// Whether the command `name` takes a required integer `service`.
    pub takes_service: &'a dyn Fn(&str) -> Option<bool>,
    /// Whether the artefact prefix is registered as classed (CLS-02).
    pub classed: &'a dyn Fn(&str) -> bool,
}

impl std::fmt::Debug for Known<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Known")
            .field("bundles", &self.bundles)
            .finish_non_exhaustive()
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 63
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Every problem of the practices as registered, one line each
/// (SLC-01.11, SLC-01.23); empty when all is well.
#[must_use]
pub fn problems(declared: &[Declared<'_>], known: &Known<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for practice in declared {
        let key = practice.key;
        if Practice::parse(key).is_none() {
            out.push(format!(
                "lifecycle practice `{key}` is none of the eight practices of SLC-01"
            ));
        }
        if seen.contains(&key) {
            out.push(format!("lifecycle practice `{key}` is registered twice"));
        }
        seen.push(key);
        if !known.bundles.contains(&practice.bundle) {
            out.push(format!(
                "lifecycle practice `{key}` names the unknown bundle `{}`",
                practice.bundle
            ));
        }
        let Some(records) = &practice.records else { continue };
        if !is_name(records.table) || !is_name(records.service_column) {
            out.push(format!(
                "lifecycle practice `{key}` must name the table of its records and their mandatory service column"
            ));
        }
        if records.writes.is_empty() {
            out.push(format!(
                "lifecycle practice `{key}` keeps records but names no command that writes them"
            ));
        }
        for command in records.writes {
            match (known.takes_service)(command) {
                None => out.push(format!(
                    "lifecycle practice `{key}` names the unknown command `{command}`"
                )),
                Some(false) => out.push(format!(
                    "lifecycle practice `{key}`: command `{command}` does not require the integer `service`"
                )),
                Some(true) => {}
            }
        }
        if let Some(prefix) = records.prefix
            && !(known.classed)(prefix)
        {
            out.push(format!(
                "lifecycle practice `{key}`: its artefacts `{prefix}` have no class (CLS-02)"
            ));
        }
    }
    out
}
