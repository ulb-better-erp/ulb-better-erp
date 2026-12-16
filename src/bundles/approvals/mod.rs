//! Bundle `approvals` (#43, first slice #44; ANF-04, ANF-05): approval
//! rules by role, artifact type and space (`okf/architecture/approvals.md`).
//!
//! The rules (which rule applies, who may approve, when a document is
//! approved) are in the crate `ulb_bundle_approvals`; this module stores
//! rules and approvals, loads the roles a person holds where a document
//! lives, and offers the workflow condition `approvals.approved`:
//!
//! * **See the rules:** everyone signed in, the rules of spaces they see.
//! * **Add and remove a rule:** [`MANAGE`] where the rule takes effect: on
//!   the space's team for a rule with a space, on the root for a rule of a
//!   type in every space.
//! * **See a document's approvals and approve it:** whoever sees the
//!   artifact; approving needs a role of a rule that applies, held for the
//!   document's place, and never a writer of the document ([`WriterSource`]).
//! * **RACI/DACI (#45):** a rule also names the part its role's holders
//!   play (do, approve, consult, inform); only approving rules gate. Each
//!   artifact type names its parts by RACI or DACI ([`set_method`]).
//! * **Workflows:** a transition with the condition `approvals.approved`
//!   runs only when every applicable rule has an approval of someone who
//!   did not write the document.

mod commands;
mod demo;
mod documents;
mod methods;
mod models;
mod rules;

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;

use ulb_core::{Classified, InformationClass};

pub use documents::{ApprovalView, Holder, MAX_HOLDERS, RuleState, StatusView, approve, is_approved, status, withdraw};
pub use methods::{MethodView, method_of, methods, set_method};
pub use models::{Approval, ApprovalMethod, ApprovalRule};
pub use rules::{RuleView, create, delete, index};

use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = ulb_bundle_approvals::KEY;

/// The key that lets an account add and remove approval rules where they
/// take effect.
pub const MANAGE: &str = "approvals.manage";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["workflows"],
        description: "Approvals by roles: rules per artifact type and space, four-eyes rule, workflow condition (ANF-04, ANF-05).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: false,
        description: "Add and remove approval rules: for a space on its team, for a type in every space on the root.",
    }
}

/// A rule names a role, a type and a space, never a person [D].
impl Classified for ApprovalRule {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The method of an artifact type: process data, no person [D].
impl Classified for ApprovalMethod {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Who approved which document: shown only to who sees the artifact, the
/// approver only to who may see them as a person (RCH-02).
impl Classified for Approval {
    const CLASS: InformationClass = InformationClass::V2;
}

/// What a writer source returns: the accounts that wrote the document.
pub type WritersFuture = Pin<Box<dyn Future<Output = laravel::Result<BTreeSet<u64>>> + Send>>;

/// Who wrote the documents of an artifact type (the four-eyes rule): the
/// bundle of the type registers it with `inventory::submit!` next to its
/// code. A type without one cannot be approved: no rule may name it, and
/// a rule of a space approves none of its documents.
#[derive(Debug)]
pub struct WriterSource {
    /// The artifact type, such as `TK`.
    pub prefix: &'static str,
    /// The bundle that offers it.
    pub bundle: &'static str,
    /// The accounts that wrote the document with this number.
    pub writers: fn(u64) -> WritersFuture,
}

inventory::collect!(WriterSource);

/// What an approval hook returns.
pub type ApprovedFuture = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;

/// What the bundle of an artifact type does once a document of it is
/// approved, whichever door the last approval came through: the bundle of
/// the type registers it with `inventory::submit!` next to its code (a
/// service draft moves to its next phase, SVC-04). It runs after the
/// approval is stored; an error reaches the approver.
#[derive(Debug)]
pub struct OnApproved {
    /// The artifact type, such as `SV`.
    pub prefix: &'static str,
    /// The bundle that offers it.
    pub bundle: &'static str,
    /// Called with the document's number.
    pub run: fn(u64) -> ApprovedFuture,
}

inventory::collect!(OnApproved);

/// The approval hook of artifact type `prefix`.
#[must_use]
pub fn on_approved(prefix: &str) -> Option<&'static OnApproved> {
    inventory::iter::<OnApproved>
        .into_iter()
        .find(|hook| hook.prefix == prefix)
}

/// The writer source of artifact type `prefix`.
#[must_use]
pub fn writer_source(prefix: &str) -> Option<&'static WriterSource> {
    inventory::iter::<WriterSource>
        .into_iter()
        .find(|source| source.prefix == prefix)
}

/// The artifact types that can be approved, sorted.
#[must_use]
pub fn approvable() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = inventory::iter::<WriterSource>
        .into_iter()
        .map(|source| source.prefix)
        .collect();
    all.sort_unstable();
    all
}

/// Problems of the registered writer sources: a type twice would make the
/// four-eyes rule ambiguous, a type no resolver knows would never match.
#[must_use]
pub fn writer_problems() -> Vec<String> {
    let all: Vec<&WriterSource> = inventory::iter::<WriterSource>.into_iter().collect();
    let mut problems = Vec::new();
    for (index, source) in all.iter().enumerate() {
        if all[..index].iter().any(|other| other.prefix == source.prefix) {
            problems.push(format!(
                "writers of artifact type `{}` are registered twice",
                source.prefix
            ));
        }
        match crate::references::type_of(source.prefix) {
            None => problems.push(format!("writers of unknown artifact type `{}`", source.prefix)),
            Some(kind) if kind.bundle != source.bundle => problems.push(format!(
                "writers of artifact type `{}` come from bundle `{}`, the type from `{}`",
                source.prefix, source.bundle, kind.bundle
            )),
            Some(_) => {}
        }
    }
    let hooks: Vec<&OnApproved> = inventory::iter::<OnApproved>.into_iter().collect();
    for (index, hook) in hooks.iter().enumerate() {
        if hooks[..index].iter().any(|other| other.prefix == hook.prefix) {
            problems.push(format!(
                "approval hook of artifact type `{}` is registered twice",
                hook.prefix
            ));
        }
        if writer_source(hook.prefix).is_none_or(|source| source.bundle != hook.bundle) {
            problems.push(format!(
                "approval hook of artifact type `{}` from bundle `{}` has no writer source of that bundle",
                hook.prefix, hook.bundle
            ));
        }
    }
    problems
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "approvals belong to a document or ticket and are found through it (#394)" }
}
