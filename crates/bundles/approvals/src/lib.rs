//! Bundle `approvals` (#43, first slice #44; ANF-04, ANF-05): approval
//! rules by role, artifact type and space, free of the web framework
//! (`okf/ops/bundles.md`).
//!
//! * A [`Rule`] binds a role (`core.roles`, defined at run time) to an
//!   artifact type, to a space, or to both. A rule applies to a document
//!   when every target it names matches ([`applies`]).
//! * A document is approved when every rule that applies to it has an
//!   approval ([`approved`]); a document no rule applies to is not
//!   approved, so a workflow condition never passes by accident.
//! * Whoever wrote the document never approves it, whatever roles they
//!   hold ([`approve`]); the four-eyes rule is checked before the role.
//! * The workflow condition `approvals.approved` ([`CONDITION`]) lets a
//!   workflow transition run only on an approved document (bundle
//!   `workflows`).

use std::collections::BTreeSet;

use thiserror::Error;
use ulb_core::org::roles::reaches;
use ulb_core::org::{OrgTree, UnitId};

/// The bundle's key.
pub const KEY: &str = "approvals";

/// The workflow condition this bundle registers: every rule that applies
/// to the document has an approval.
pub const CONDITION: &str = "approvals.approved";

/// Most approval rules of one installation [V]: a department sets up a
/// few per type and space, not thousands.
pub const MAX_RULES: usize = 500;

/// Longest artifact type prefix, as the references allow (`TK`, `WI`).
const MAX_TYPE_BYTES: usize = 16;

/// How the people of a document are named (ANF-06, #45): RACI for
/// requirements and services, DACI for decision points [D]. Both have the
/// same four parts ([`Part`]); the method only names them. An artifact type
/// uses RACI unless it is set to DACI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Method {
    /// Responsible, Accountable, Consulted, Informed.
    Raci,
    /// Driver, Approver, Contributors, Informed.
    Daci,
}

impl Method {
    /// Every method, in the order the settings show them.
    pub const ALL: [Self; 2] = [Self::Raci, Self::Daci];

    /// Its key, as stored and sent.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Raci => "raci",
            Self::Daci => "daci",
        }
    }

    /// The method with key `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|method| method.key() == key)
    }

    /// The letter of `part` in this method, such as `A` or `D`.
    #[must_use]
    pub const fn letter(self, part: Part) -> char {
        match (self, part) {
            (Self::Raci, Part::Do) => 'R',
            (Self::Daci, Part::Do) => 'D',
            (_, Part::Approve) => 'A',
            (_, Part::Consult) => 'C',
            (_, Part::Inform) => 'I',
        }
    }
}

/// What the holders of a rule's role do with a document. Only
/// [`Part::Approve`] gates it; the others are shown beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// RACI's Responsible, DACI's Driver: does the work, drives it.
    Do,
    /// RACI's Accountable, DACI's Approver: approves.
    Approve,
    /// Consulted, Contributors: asked before.
    Consult,
    /// Informed: told after.
    Inform,
}

impl Part {
    /// Every part, in the order of the letters.
    pub const ALL: [Self; 4] = [Self::Do, Self::Approve, Self::Consult, Self::Inform];

    /// Its key, as stored and sent.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Do => "do",
            Self::Approve => "approve",
            Self::Consult => "consult",
            Self::Inform => "inform",
        }
    }

    /// The part with key `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.key() == key)
    }
}

/// An approval rule: whoever holds `role_id` for the document's place
/// approves documents of `artifact_type` and/or in `space_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The rule's row.
    pub id: u64,
    /// The role whose holders approve.
    pub role_id: u64,
    /// The artifact type prefix, such as `TK`; `None` for every type.
    pub artifact_type: Option<String>,
    /// The space; `None` for every space.
    pub space_id: Option<u64>,
    /// What the role's holders do; only [`Part::Approve`] gates.
    pub part: Part,
}

/// Why a rule cannot be stored.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RuleError {
    /// The rule names neither a type nor a space: it would bind every
    /// document of the installation.
    #[error("an approval rule needs an artifact type, a space or both")]
    NoTarget,
    /// The type is no registered artifact type that names its writers.
    #[error("artifact type `{0}` cannot be approved: it is unknown or names no writers")]
    UnknownType(String),
    /// More than [`MAX_RULES`] rules.
    #[error("at most {MAX_RULES} approval rules")]
    TooMany,
}

/// Checks a new rule: a target, a type among `approvable` (the types that
/// name their writers), room for one more rule besides `existing`.
///
/// # Errors
///
/// The first [`RuleError`] found.
pub fn check_rule(
    artifact_type: Option<&str>,
    space_id: Option<u64>,
    approvable: &[&str],
    existing: usize,
) -> Result<(), RuleError> {
    if artifact_type.is_none() && space_id.is_none() {
        return Err(RuleError::NoTarget);
    }
    if let Some(prefix) = artifact_type
        && (prefix.len() > MAX_TYPE_BYTES || !approvable.contains(&prefix))
    {
        return Err(RuleError::UnknownType(prefix.to_owned()));
    }
    if existing >= MAX_RULES {
        return Err(RuleError::TooMany);
    }
    Ok(())
}

/// Whether `rule` applies to a document of type `prefix` in `space`:
/// every target the rule names matches. A rule with a space never applies
/// to a document of no space.
#[must_use]
pub fn applies(rule: &Rule, prefix: &str, space: Option<u64>) -> bool {
    rule.artifact_type.as_deref().is_none_or(|kind| kind == prefix)
        && rule.space_id.is_none_or(|rule_space| space == Some(rule_space))
}

/// The rules of `rules` that apply to a document of type `prefix` in
/// `space`, every part, in the order given.
#[must_use]
pub fn involved<'a>(rules: &'a [Rule], prefix: &str, space: Option<u64>) -> Vec<&'a Rule> {
    rules.iter().filter(|rule| applies(rule, prefix, space)).collect()
}

/// The approval rules of `rules` ([`Part::Approve`]) that apply to a
/// document of type `prefix` in `space`, in the order given; only these
/// gate it.
#[must_use]
pub fn applicable<'a>(rules: &'a [Rule], prefix: &str, space: Option<u64>) -> Vec<&'a Rule> {
    involved(rules, prefix, space)
        .into_iter()
        .filter(|rule| rule.part == Part::Approve)
        .collect()
}

/// The rules of `applicable` that have no approval yet; `given` holds the
/// ids of the rules approved for the document.
#[must_use]
pub fn pending<'a>(applicable: &[&'a Rule], given: &BTreeSet<u64>) -> Vec<&'a Rule> {
    applicable
        .iter()
        .copied()
        .filter(|rule| !given.contains(&rule.id))
        .collect()
}

/// Whether the document is approved: at least one rule applies and every
/// one has an approval.
#[must_use]
pub fn approved(applicable: &[&Rule], given: &BTreeSet<u64>) -> bool {
    !applicable.is_empty() && pending(applicable, given).is_empty()
}

/// Why an account may not approve a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Refusal {
    /// No approval rule applies to the document.
    #[error("no approval rule applies to this document")]
    NoRule,
    /// The account wrote the document (four-eyes rule).
    #[error("whoever wrote a document cannot approve it")]
    Writer,
    /// Every rule the account could approve has an approval already.
    #[error("the document has every approval you can give")]
    Done,
    /// The account holds no role of a rule still open.
    #[error("you hold no role that approves this document")]
    NoRole,
}

impl Refusal {
    /// HTTP status: `422` without a rule, `409` when nothing is left to
    /// approve, else `403`.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::NoRule => 422,
            Self::Done => 409,
            Self::Writer | Self::NoRole => 403,
        }
    }
}

/// The rules an account approves now: the open rules of `applicable`
/// whose role it holds (`held`, role ids held for the document's place).
/// Checked in this order: a rule applies, the account did not write the
/// document, it holds the role of an open rule.
///
/// # Errors
///
/// The first [`Refusal`] found.
pub fn approve<'a>(
    applicable: &[&'a Rule],
    given: &BTreeSet<u64>,
    held: &BTreeSet<u64>,
    is_writer: bool,
) -> Result<Vec<&'a Rule>, Refusal> {
    if applicable.is_empty() {
        return Err(Refusal::NoRule);
    }
    if is_writer {
        return Err(Refusal::Writer);
    }
    let mine: Vec<&Rule> = applicable
        .iter()
        .copied()
        .filter(|rule| held.contains(&rule.role_id))
        .collect();
    let open: Vec<&Rule> = mine.iter().copied().filter(|rule| !given.contains(&rule.id)).collect();
    match (mine.is_empty(), open.is_empty()) {
        (true, _) => Err(Refusal::NoRole),
        (false, true) => Err(Refusal::Done),
        (false, false) => Ok(open),
    }
}

/// One role assignment as it takes effect: the role, the unit it was
/// assigned for and the unit that owns the role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleGrant {
    /// The role.
    pub role_id: u64,
    /// The unit the role was assigned for; it holds there and below.
    pub scope: UnitId,
    /// The unit that owns the role.
    pub owner: UnitId,
}

/// The roles among `grants` that a member of `units` holds on `target`,
/// by the same rule as a permission (`ulb_core::org::roles::Actor::holds`): the
/// target is visible to them, the grant's scope covers it, lies in the
/// subtree of the role's owner and is reached as a member.
#[must_use]
pub fn roles_held(tree: &OrgTree, units: &[UnitId], grants: &[RoleGrant], target: UnitId) -> BTreeSet<u64> {
    if !tree.can_see(units, target) {
        return BTreeSet::new();
    }
    grants
        .iter()
        .filter(|grant| {
            tree.is_within(target, grant.scope)
                && tree.is_within(grant.scope, grant.owner)
                && reaches(tree, units, grant.scope)
        })
        .map(|grant| grant.role_id)
        .collect()
}

#[cfg(test)]
mod rules_tests;
