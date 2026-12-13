//! Transitions as pure functions: which transitions an actor sees in a
//! state, whether one may run with an input, and the document's fields
//! after it ran. The server calls these on every door, so a transition the
//! page hides cannot be run through REST or MCP either.

use std::collections::BTreeSet;

use thiserror::Error;

use crate::definition::{Condition, Definition, MAX_COMMENT_CHARS, PostFunction, Transition, Validator};

/// What is known about the actor for one document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The permission keys the actor holds on the document's team, among
    /// those the definition's conditions name.
    pub permissions: BTreeSet<String>,
    /// Whether the actor is the document's assignee.
    pub is_assignee: bool,
    /// The hook conditions that hold for the actor and the document,
    /// among those the definition's conditions name.
    pub conditions: BTreeSet<String>,
    /// Whether the actor only reads the document: they see the artifact
    /// but not its space, as the requester of a ticket. A reader runs no
    /// transition, whatever the workflow's conditions say (#37).
    pub reader_only: bool,
}

impl Facts {
    fn meets(&self, condition: &Condition) -> bool {
        match condition {
            Condition::Permission { key } => self.permissions.contains(key),
            Condition::Assignee {} => self.is_assignee,
            Condition::Hook { key } => self.conditions.contains(key),
        }
    }
}

/// The input of a transition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransitionInput {
    /// A comment, stored with the transition.
    pub comment: Option<String>,
}

impl TransitionInput {
    /// The comment without surrounding blanks; `None` when blank.
    #[must_use]
    pub fn comment(&self) -> Option<&str> {
        self.comment
            .as_deref()
            .map(str::trim)
            .filter(|comment| !comment.is_empty())
    }
}

/// The fields of a document the engine keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    /// Key of its state.
    pub state: String,
    /// Account id of its assignee.
    pub assignee: Option<u64>,
    /// Its resolution, such as "Erledigt".
    pub resolution: Option<String>,
}

/// Why a transition may not run.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Refusal {
    /// The workflow has no transition with this key.
    #[error("the workflow has no transition `{0}`")]
    UnknownTransition(String),
    /// The transition does not start from the document's state.
    #[error("transition `{0}` does not start from state `{1}`")]
    NotFromState(String, String),
    /// A condition does not hold for the actor.
    #[error("transition `{0}` is not allowed: {1}")]
    Condition(String, &'static str),
    /// A validator refuses the input.
    #[error("transition `{0}` needs {1}")]
    Validator(String, &'static str),
    /// The actor only reads the document ([`Facts::reader_only`]).
    #[error("transition `{0}` is not allowed: only the team of the space runs transitions")]
    ReaderOnly(String),
    /// The comment is longer than [`MAX_COMMENT_CHARS`].
    #[error("the comment has more than {MAX_COMMENT_CHARS} characters")]
    CommentTooLong,
}

impl Refusal {
    /// HTTP status of the refusal: `403` for a condition, else `422`.
    #[must_use]
    pub const fn status(&self) -> u16 {
        match self {
            Self::Condition(..) | Self::ReaderOnly(_) => 403,
            _ => 422,
        }
    }
}

fn starts_from(transition: &Transition, state: &str) -> bool {
    transition.from.is_empty() || transition.from.iter().any(|from| from == state)
}

fn condition_text(condition: &Condition) -> &'static str {
    match condition {
        Condition::Permission { .. } => "a permission is missing",
        Condition::Assignee {} => "only the assignee may run it",
        Condition::Hook { .. } => "a condition of the workflow does not hold",
    }
}

/// The transitions the actor may start in `state`, in the definition's
/// order. Validators are not checked: they judge the input, not the actor.
#[must_use]
pub fn available<'a>(definition: &'a Definition, state: &str, facts: &Facts) -> Vec<&'a Transition> {
    definition
        .transitions
        .iter()
        .filter(|transition| {
            !facts.reader_only && starts_from(transition, state) && transition.conditions.iter().all(|c| facts.meets(c))
        })
        .collect()
}

/// Whether the transition `key` may run in `state` for the actor with
/// `input`. Checked in this order: the transition, its start state, the
/// actor's side (a reader runs none), its conditions, the comment's
/// length, its validators.
///
/// # Errors
///
/// The first [`Refusal`] found.
pub fn check<'a>(
    definition: &'a Definition,
    state: &str,
    key: &str,
    facts: &Facts,
    input: &TransitionInput,
) -> Result<&'a Transition, Refusal> {
    let transition = definition
        .transition(key)
        .ok_or_else(|| Refusal::UnknownTransition(key.to_owned()))?;
    if !starts_from(transition, state) {
        return Err(Refusal::NotFromState(key.to_owned(), state.to_owned()));
    }
    if facts.reader_only {
        return Err(Refusal::ReaderOnly(key.to_owned()));
    }
    if let Some(condition) = transition.conditions.iter().find(|condition| !facts.meets(condition)) {
        return Err(Refusal::Condition(key.to_owned(), condition_text(condition)));
    }
    if input
        .comment()
        .is_some_and(|comment| comment.chars().count() > MAX_COMMENT_CHARS)
    {
        return Err(Refusal::CommentTooLong);
    }
    for validator in &transition.validators {
        match validator {
            Validator::Comment {} if input.comment().is_none() => {
                return Err(Refusal::Validator(key.to_owned(), "a comment"));
            }
            Validator::Comment {} => {}
        }
    }
    Ok(transition)
}

/// The feedback text of `transition` for `artifact`, placeholders filled
/// in with the label of the state reached (#39); `None` without one.
#[must_use]
pub fn feedback(definition: &Definition, transition: &Transition, artifact: &str) -> Option<String> {
    let message = transition.post_functions.iter().find_map(|post| match post {
        PostFunction::Feedback { message } => Some(message),
        _ => None,
    })?;
    let state = definition
        .state(&transition.to)
        .map_or(transition.to.as_str(), |state| state.label.as_str());
    Some(crate::definition::feedback_text(
        message,
        artifact,
        state,
        &transition.label,
    ))
}

/// The document's fields after `transition` ran for `actor`, and the keys
/// of the hooks still to run, in order.
#[must_use]
pub fn apply(transition: &Transition, fields: &Fields, actor: u64) -> (Fields, Vec<String>) {
    let mut after = fields.clone();
    after.state.clone_from(&transition.to);
    let mut hooks = Vec::new();
    for post in &transition.post_functions {
        match post {
            PostFunction::AssignToActor {} => after.assignee = Some(actor),
            PostFunction::Unassign {} => after.assignee = None,
            PostFunction::SetResolution { value } => after.resolution = Some(value.trim().to_owned()),
            PostFunction::ClearResolution {} => after.resolution = None,
            PostFunction::Hook { key } => hooks.push(key.clone()),
            PostFunction::Feedback { .. } => {}
        }
    }
    (after, hooks)
}
