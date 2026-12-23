//! The persons of a service draft (SLC-09.1, SLC-09.2,
//! `okf/requirements/slc/SLC-09.md`): its product owner (one, from phase
//! 1), its project lead and the expert group of each decision point. They
//! stand beside the record, never in its fields, so the register (SVC-02)
//! names no person. Experts advise; who approves stays the approval rule
//! (SVC-04).

use std::collections::BTreeSet;

use crate::phase::LAST_POINT;

/// Most experts one decision point names [V]: a group, not a mailing list.
pub const MAX_EXPERTS: usize = 12;

/// How an account takes part in a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Owns the service for the library; one per draft.
    ProductOwner,
    /// Leads the project that builds it; at most one.
    ProjectLead,
    /// Advises at decision point `n` (1 to [`LAST_POINT`]).
    Expert(u8),
    /// Submitted the idea or is asked for feedback (SLC-09.3): reads a
    /// narrow view of the draft, never edits it.
    Stakeholder,
}

impl Role {
    /// The stored text; an expert's decision point is stored apart.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::ProductOwner => "product_owner",
            Self::ProjectLead => "project_lead",
            Self::Expert(_) => "expert",
            Self::Stakeholder => "stakeholder",
        }
    }

    /// The input field that names it.
    #[must_use]
    pub const fn field(self) -> &'static str {
        match self {
            Self::Expert(_) => "experts",
            other => other.key(),
        }
    }

    /// The decision point of an expert.
    #[must_use]
    pub const fn point(self) -> Option<u8> {
        match self {
            Self::Expert(point) => Some(point),
            _ => None,
        }
    }

    /// The role stored as `key` and `point`, or `None`.
    #[must_use]
    pub fn parse(key: &str, point: Option<u8>) -> Option<Self> {
        match (key, point) {
            ("product_owner", None) => Some(Self::ProductOwner),
            ("project_lead", None) => Some(Self::ProjectLead),
            ("stakeholder", None) => Some(Self::Stakeholder),
            ("expert", Some(point)) if (1..=LAST_POINT).contains(&point) => Some(Self::Expert(point)),
            _ => None,
        }
    }

    /// The plain German name.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::ProductOwner => "Product Owner".to_owned(),
            Self::ProjectLead => "Projektleitung".to_owned(),
            Self::Expert(point) => format!("Expertengruppe Entscheidungspunkt {point}"),
            Self::Stakeholder => "Stakeholder".to_owned(),
        }
    }
}

/// What an editor names: the whole set, replacing the one before.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Naming {
    pub product_owner: Option<u64>,
    pub project_lead: Option<u64>,
    /// `(decision point, accounts)`.
    pub experts: Vec<(u8, Vec<u64>)>,
}

/// The naming checked: a product owner, decision points 1 to
/// [`LAST_POINT`] each once with at most [`MAX_EXPERTS`] experts, nobody
/// twice in one group, and only accounts `may_name` admits. An account the
/// editor may not name is refused like an unknown one.
///
/// # Errors
///
/// Every problem, one per entry, each naming its field.
pub fn check(naming: &Naming, may_name: impl Fn(u64) -> bool) -> Result<Vec<(u64, Role)>, Vec<String>> {
    let mut problems = Vec::new();
    let mut parties = Vec::new();
    match naming.product_owner {
        Some(id) => parties.push((id, Role::ProductOwner)),
        None => problems.push("product_owner: a draft needs its product owner".to_owned()),
    }
    if let Some(id) = naming.project_lead {
        parties.push((id, Role::ProjectLead));
    }
    experts(&naming.experts, &mut parties, &mut problems);
    for (id, role) in &parties {
        if !may_name(*id) {
            problems.push(format!("{}: account {id} is no person you can name", role.field()));
        }
    }
    if problems.is_empty() {
        Ok(parties)
    } else {
        Err(problems)
    }
}

/// The experts of each decision point into `parties`, problems into
/// `problems`.
fn experts(named: &[(u8, Vec<u64>)], parties: &mut Vec<(u64, Role)>, problems: &mut Vec<String>) {
    let mut points = BTreeSet::new();
    for (point, accounts) in named {
        if !(1..=LAST_POINT).contains(point) {
            problems.push(format!("experts: decision point {point} is not 1 to {LAST_POINT}"));
            continue;
        }
        if !points.insert(*point) {
            problems.push(format!("experts: decision point {point} is named twice"));
        }
        if accounts.len() > MAX_EXPERTS {
            problems.push(format!("experts: at most {MAX_EXPERTS} for decision point {point}"));
        }
        let mut seen = BTreeSet::new();
        for id in accounts {
            if seen.insert(*id) {
                parties.push((*id, Role::Expert(*point)));
            } else {
                problems.push(format!(
                    "experts: account {id} is named twice for decision point {point}"
                ));
            }
        }
    }
}

/// The words of a service name that count for a duplicate hint: lower
/// case, letters and digits, at least four characters.
fn words(name: &str) -> BTreeSet<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 4)
        .map(str::to_owned)
        .collect()
}

/// The candidates whose name is similar to `name` (SLC-09.4): they share a
/// word of four characters or more, or one name holds the other. In the
/// candidates' order.
#[must_use]
pub fn similar<'a, T>(name: &str, candidates: &'a [(T, String)]) -> Vec<&'a T> {
    let wanted = words(name);
    let whole = name.trim().to_lowercase();
    candidates
        .iter()
        .filter(|(_, other)| {
            let other_whole = other.trim().to_lowercase();
            let holds = !whole.is_empty()
                && !other_whole.is_empty()
                && (other_whole.contains(&whole) || whole.contains(&other_whole));
            holds || !words(other).is_disjoint(&wanted)
        })
        .map(|(item, _)| item)
        .collect()
}

/// The groups of the five phases in the handbook (SLC-09.13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Segment {
    /// Phase 1.
    Creation,
    /// Phases 2 and 3.
    Engineering,
    /// Phases 4 and 5.
    Management,
}

impl Segment {
    /// The group of `phase`.
    #[must_use]
    pub const fn of(phase: crate::phase::Phase) -> Self {
        match phase.number() {
            1 => Self::Creation,
            2 | 3 => Self::Engineering,
            _ => Self::Management,
        }
    }

    /// The name the handbook gives it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Creation => "Service Creation",
            Self::Engineering => "Service Engineering",
            Self::Management => "Service Management",
        }
    }
}

#[cfg(test)]
#[path = "parties_tests.rs"]
mod tests;
