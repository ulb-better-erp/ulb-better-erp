//! Bundle `workflows` (#37, first slice #38; WF-01): a workflow engine for
//! documents like Jira's (`okf/architecture/workflows.md`).
//!
//! The rules (definition checks, transitions, post-functions) are in the
//! crate `ulb_bundle_workflows`; this module stores the workflows and their
//! versions, binds artifact types to them, keeps each document's state and
//! history, and checks the rights:
//!
//! * **See workflows:** everyone signed in; a definition names no persons.
//! * **Change workflows and bindings:** the root-only key [`MANAGE`].
//! * **See a document's state and run a transition:** whoever sees the
//!   artifact (its type's resolver, `crate::references`), and the
//!   transition's conditions hold. The server checks them on every door.

mod commands;
mod definitions;
mod demo;
mod documents;
mod models;
mod page;

use std::future::Future;
use std::pin::Pin;

use ulb_bundle_workflows::{self as rules, DefinitionError, Known};
use ulb_core::{Classified, InformationClass};

pub use definitions::{
    BindingView, VersionView, WorkflowDetail, WorkflowSummary, add_version, bind, bindings, create, index, show,
};
pub use documents::{DocumentView, HistoryView, Person, TransitionView, document, space_of, transition};
pub use models::{Workflow, WorkflowBinding, WorkflowDocument, WorkflowTransition, WorkflowVersion};

use crate::org::load_tree;
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

/// The key that lets an account create workflows, add versions and bind
/// artifact types; root-only, because workflows are instance-wide.
pub const MANAGE: &str = "workflows.manage";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[],
        description: "Workflow engine for documents: versioned states, transitions, conditions and post-functions (WF-01).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: true,
        description: "Create workflows, add versions and choose which artifact type runs on which workflow.",
    }
}

/// Process data: states and transitions, no person and no content [D].
impl Classified for Workflow {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Like its workflow.
impl Classified for WorkflowVersion {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Like its workflow.
impl Classified for WorkflowBinding {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The state of an artifact: shown only to who sees the artifact, whose
/// class is at most V2 in zone N (`references::may_show`).
impl Classified for WorkflowDocument {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A comment on a transition is text about the artifact, like its own
/// entries.
impl Classified for WorkflowTransition {
    const CLASS: InformationClass = InformationClass::V2;
}

/// What a post-function hook gets: the artifact and the transition that
/// ran, and who ran it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCall {
    /// The artifact's ID, such as `TK-3`.
    pub artifact: String,
    /// The transition's key.
    pub transition: String,
    /// The state before.
    pub from: String,
    /// The state after.
    pub to: String,
    /// The account that ran the transition.
    pub actor_id: u64,
}

/// What a hook returns; an error rolls the transition back.
pub type HookFuture = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;

/// A post-function another bundle offers to workflows (`{"type": "hook",
/// "key": ...}`), registered with `inventory::submit!` next to its code. It
/// runs in the transition's database transaction, and only while its
/// bundle is on for the document's space.
#[derive(Debug)]
pub struct PostHook {
    /// Key, such as `tickets.close`.
    pub key: &'static str,
    /// The bundle that offers it.
    pub bundle: &'static str,
    /// What it does, for the editor.
    pub description: &'static str,
    /// The implementation.
    pub run: fn(HookCall) -> HookFuture,
}

inventory::collect!(PostHook);

/// Every registered hook, sorted by key.
#[must_use]
pub fn hooks() -> Vec<&'static PostHook> {
    let mut all: Vec<&'static PostHook> = inventory::iter::<PostHook>.into_iter().collect();
    all.sort_by_key(|hook| hook.key);
    all
}

/// The hook registered under `key`.
#[must_use]
pub fn hook(key: &str) -> Option<&'static PostHook> {
    inventory::iter::<PostHook>.into_iter().find(|hook| hook.key == key)
}

/// Problems of the registered hooks, one per entry; a key twice or an
/// invalid key would make a definition ambiguous.
#[must_use]
pub fn hook_problems() -> Vec<String> {
    let all = hooks();
    let mut problems = Vec::new();
    for (index, hook) in all.iter().enumerate() {
        if !rules::valid_key(hook.key) {
            problems.push(format!("post-function hook `{}` has no valid key", hook.key));
        }
        if all[..index].iter().any(|other| other.key == hook.key) {
            problems.push(format!("post-function hook `{}` is registered twice", hook.key));
        }
    }
    problems
}

/// What a chooser returns: the workflow a document starts on, none for the
/// workflow bound to its type.
pub type ChooseFuture = Pin<Box<dyn Future<Output = laravel::Result<Option<u64>>> + Send>>;

/// Picks the workflow of one document of an artifact type before it
/// starts, instead of the one workflow bound to the type (TKT-07: a
/// ticket's category names its flow). Registered with `inventory::submit!`
/// by the bundle of the type; a document that started keeps its version.
#[derive(Debug)]
pub struct WorkflowChooser {
    /// The artifact type, such as `TK`.
    pub prefix: &'static str,
    /// The bundle that offers it.
    pub bundle: &'static str,
    /// Called with the document's number; `None` falls back to the binding.
    pub choose: fn(u64) -> ChooseFuture,
}

inventory::collect!(WorkflowChooser);

/// The chooser of artifact type `prefix`.
#[must_use]
pub fn chooser(prefix: &str) -> Option<&'static WorkflowChooser> {
    inventory::iter::<WorkflowChooser>
        .into_iter()
        .find(|chooser| chooser.prefix == prefix)
}

/// Problems of the registered choosers: a type with two choosers would
/// start its documents on either.
#[must_use]
pub fn chooser_problems() -> Vec<String> {
    let all: Vec<&WorkflowChooser> = inventory::iter::<WorkflowChooser>.into_iter().collect();
    all.iter()
        .enumerate()
        .filter(|(index, chooser)| all[..*index].iter().any(|other| other.prefix == chooser.prefix))
        .map(|(_, chooser)| {
            format!(
                "workflow chooser of artifact type `{}` is registered twice",
                chooser.prefix
            )
        })
        .collect()
}

/// What a hook condition is asked: the artifact, its space, and who
/// wants to run a transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionCall {
    /// The artifact's ID, such as `TK-3`.
    pub artifact: String,
    /// The artifact's space, `None` when it belongs to none.
    pub space: Option<u64>,
    /// The account that wants to run a transition.
    pub actor_id: u64,
}

/// What a hook condition answers: whether it holds.
pub type ConditionFuture = Pin<Box<dyn Future<Output = laravel::Result<bool>> + Send>>;

/// A condition another bundle offers to workflows (`{"type": "hook",
/// "key": ...}` among a transition's conditions), registered with
/// `inventory::submit!` next to its code, such as `approvals.approved`
/// (#44). It holds only while its bundle is on for the document's space:
/// a switched-off bundle blocks the transition rather than letting it
/// pass unchecked.
#[derive(Debug)]
pub struct ConditionHook {
    /// Key, such as `approvals.approved`.
    pub key: &'static str,
    /// The bundle that offers it.
    pub bundle: &'static str,
    /// What it checks, for the editor.
    pub description: &'static str,
    /// The implementation.
    pub holds: fn(ConditionCall) -> ConditionFuture,
}

inventory::collect!(ConditionHook);

/// Every registered hook condition, sorted by key.
#[must_use]
pub fn conditions() -> Vec<&'static ConditionHook> {
    let mut all: Vec<&'static ConditionHook> = inventory::iter::<ConditionHook>.into_iter().collect();
    all.sort_by_key(|condition| condition.key);
    all
}

/// The hook condition registered under `key`.
#[must_use]
pub fn condition(key: &str) -> Option<&'static ConditionHook> {
    inventory::iter::<ConditionHook>
        .into_iter()
        .find(|condition| condition.key == key)
}

/// Problems of the registered hook conditions, one per entry, as for the
/// post-function hooks ([`hook_problems`]).
#[must_use]
pub fn condition_problems() -> Vec<String> {
    let all = conditions();
    let mut problems = Vec::new();
    for (index, condition) in all.iter().enumerate() {
        if !rules::valid_key(condition.key) {
            problems.push(format!("condition hook `{}` has no valid key", condition.key));
        }
        if all[..index].iter().any(|other| other.key == condition.key) {
            problems.push(format!("condition hook `{}` is registered twice", condition.key));
        }
    }
    problems
}

/// What a feedback receiver gets (#39, TKT-06): the artifact, the text with
/// its placeholders filled in, and who ran the transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackCall {
    /// The artifact's ID, such as `TK-3`.
    pub artifact: String,
    /// The message to the requesters.
    pub text: String,
    /// The account that ran the transition.
    pub actor_id: u64,
}

/// The bundle of an artifact type that has requesters delivers a
/// transition's feedback to them (tickets: an answer to the requester and
/// a mail). Registered with `inventory::submit!` next to its code; it runs
/// in the transition's transaction, only while its bundle is on for the
/// document's space. A type without one has no requesters: its feedback
/// is skipped.
#[derive(Debug)]
pub struct FeedbackSink {
    /// The artifact type, such as `TK`.
    pub prefix: &'static str,
    /// The bundle that offers it.
    pub bundle: &'static str,
    /// The implementation.
    pub run: fn(FeedbackCall) -> HookFuture,
}

inventory::collect!(FeedbackSink);

/// The feedback receiver of artifact type `prefix`.
#[must_use]
pub fn feedback_sink(prefix: &str) -> Option<&'static FeedbackSink> {
    inventory::iter::<FeedbackSink>
        .into_iter()
        .find(|sink| sink.prefix == prefix)
}

/// Problems of the registered feedback receivers: one type twice would
/// make the delivery ambiguous.
#[must_use]
pub fn feedback_problems() -> Vec<String> {
    let all: Vec<&FeedbackSink> = inventory::iter::<FeedbackSink>.into_iter().collect();
    all.iter()
        .enumerate()
        .filter(|(index, sink)| all[..*index].iter().any(|other| other.prefix == sink.prefix))
        .map(|(_, sink)| format!("feedback for artifact type `{}` is registered twice", sink.prefix))
        .collect()
}

/// Checks a definition against the registered permissions and hooks.
///
/// # Errors
///
/// `422` naming every problem.
pub fn parse_definition(value: &serde_json::Value) -> laravel::Result<rules::Definition> {
    let permissions: Vec<&str> = crate::roles::permissions().iter().map(|entry| entry.key).collect();
    let hooks: Vec<&str> = hooks().iter().map(|hook| hook.key).collect();
    let conditions: Vec<&str> = conditions().iter().map(|condition| condition.key).collect();
    rules::Definition::parse(
        value,
        Known {
            permissions: &permissions,
            hooks: &hooks,
            conditions: &conditions,
        },
    )
    .map_err(|problems| refused_definition(&problems))
}

fn refused_definition(problems: &[DefinitionError]) -> laravel::Error {
    let text: Vec<String> = problems.iter().map(ToString::to_string).collect();
    laravel::abort_with(422, format!("invalid workflow: {}", text.join("; ")))
}

/// Whether `user_id` holds [`MANAGE`] on the root unit.
///
/// # Errors
///
/// A database error.
pub async fn may_manage(user_id: u64) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    let Some(root) = tree.root() else { return Ok(false) };
    Ok(crate::roles::actor(user_id).await?.holds(&tree, MANAGE, root))
}

/// `403` unless `user_id` holds [`MANAGE`] on the root unit.
async fn require_manage(user_id: u64) -> laravel::Result<()> {
    if may_manage(user_id).await? {
        Ok(())
    } else {
        Err(crate::roles::refused(&ulb_core::org::roles::RoleError::Forbidden(
            MANAGE.to_owned(),
        )))
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "documents of a workflow get their source with #394" }
}
