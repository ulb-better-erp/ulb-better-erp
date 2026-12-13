//! A workflow definition and its checks: what a version must satisfy
//! before it is stored. Every check is deterministic and reports all
//! problems in the order of the definition, so the editor can show them
//! at once.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Most states of one workflow [V]; Jira's large workflows have about 30.
pub const MAX_STATES: usize = 50;

/// Most transitions of one workflow [V].
pub const MAX_TRANSITIONS: usize = 200;

/// Longest label of a workflow, state or transition, in characters.
pub const MAX_LABEL_CHARS: usize = 80;

/// Longest comment on a transition, in characters.
pub const MAX_COMMENT_CHARS: usize = 2000;

/// Longest feedback text to requesters, in characters (#39).
pub const MAX_FEEDBACK_CHARS: usize = 2000;

/// The placeholders a feedback text may use (#39): the artifact's ID, the
/// label of the state reached and of the transition.
pub const FEEDBACK_PLACEHOLDERS: [&str; 3] = ["artifact", "state", "transition"];

/// Longest key of a state, transition, permission or hook.
const MAX_KEY_BYTES: usize = 48;

/// Whether `key` is a key: 1 to 48 of `a-z`, `0-9`, `_` and `.`, starting
/// with a letter, as permission keys are written (`files.upload`).
#[must_use]
pub fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    key.len() <= MAX_KEY_BYTES
        && chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

/// The status category of a state, as Jira groups states (to do, in
/// progress, done); boards and reports read it, not the state's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Not started.
    Todo,
    /// Being worked on.
    InProgress,
    /// Finished.
    Done,
}

/// One state of a workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// Key, unique in the workflow; stored on each document.
    pub key: String,
    /// German name shown to people.
    pub label: String,
    /// Status category.
    pub category: Category,
}

/// Who may run a transition; all conditions of a transition must hold.
/// The server checks them, so no door can skip one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// The actor holds the permission `key` on the document's team (or on
    /// the root when the document belongs to no space).
    Permission {
        /// A registered permission key, such as `files.upload`.
        key: String,
    },
    /// The actor is the document's assignee. Written with braces: serde
    /// ignores extra fields of a unit variant in a tagged enum, so every
    /// variant is a struct variant and `deny_unknown_fields` holds.
    Assignee {},
    /// A condition another bundle registers under `key`, such as
    /// `approvals.approved` (#44): it holds when that bundle says so, and
    /// never while the bundle is off for the document's space.
    Hook {
        /// The registered key.
        key: String,
    },
}

/// What the input of a transition must carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Validator {
    /// A comment that is not blank.
    Comment {},
}

/// What happens after a transition, in the order given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PostFunction {
    /// The actor becomes the document's assignee.
    AssignToActor {},
    /// The document has no assignee any more.
    Unassign {},
    /// The document's resolution becomes `value`.
    SetResolution {
        /// Such as "Erledigt".
        value: String,
    },
    /// The document has no resolution any more.
    ClearResolution {},
    /// A post-function another bundle registers under `key`; it runs in
    /// the same database transaction as the transition.
    Hook {
        /// The registered key.
        key: String,
    },
    /// A message to the document's requesters (TKT-06, #39), with the
    /// placeholders of [`FEEDBACK_PLACEHOLDERS`] in double braces. The
    /// bundle of the artifact type delivers it (tickets: an answer to the
    /// requester); a type without requesters ignores it.
    Feedback {
        /// Such as "Ihre Anfrage {{artifact}} ist jetzt {{state}}."
        message: String,
    },
}

/// One transition: from some states (all states when `from` is empty, a
/// "global" transition in Jira's words) to one state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    /// Key, unique in the workflow; the commands name it.
    pub key: String,
    /// German name shown on its button.
    pub label: String,
    /// States it starts from; empty for every state.
    #[serde(default)]
    pub from: Vec<String>,
    /// The state it leads to.
    pub to: String,
    /// All must hold for the actor.
    #[serde(default)]
    pub conditions: Vec<Condition>,
    /// All must hold for the input.
    #[serde(default)]
    pub validators: Vec<Validator>,
    /// Run after the state changed, in this order.
    #[serde(default)]
    pub post_functions: Vec<PostFunction>,
}

/// A workflow version: its states, the state a document starts in, and
/// its transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    /// In the order the editor and the diagram show them.
    pub states: Vec<State>,
    /// Key of the state a new document starts in.
    pub initial: String,
    /// In the order their buttons show.
    pub transitions: Vec<Transition>,
}

/// A problem of a definition.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DefinitionError {
    /// The JSON does not have the shape of a definition.
    #[error("not a workflow definition: {0}")]
    Shape(String),
    /// No state at all.
    #[error("a workflow needs at least one state")]
    NoStates,
    /// More than [`MAX_STATES`] states.
    #[error("at most {MAX_STATES} states")]
    TooManyStates,
    /// More than [`MAX_TRANSITIONS`] transitions.
    #[error("at most {MAX_TRANSITIONS} transitions")]
    TooManyTransitions,
    /// A key that [`valid_key`] refuses.
    #[error("`{0}` is no valid key (a-z, 0-9, _ and ., starting with a letter, at most 48)")]
    BadKey(String),
    /// A blank label, or one over [`MAX_LABEL_CHARS`].
    #[error("`{0}` needs a label of 1 to {MAX_LABEL_CHARS} characters")]
    BadLabel(String),
    /// Two states with one key.
    #[error("state `{0}` is defined twice")]
    DuplicateState(String),
    /// Two transitions with one key.
    #[error("transition `{0}` is defined twice")]
    DuplicateTransition(String),
    /// The initial state is no state of the workflow.
    #[error("initial state `{0}` is no state of the workflow")]
    UnknownInitial(String),
    /// A transition names a state the workflow does not have.
    #[error("transition `{0}` names unknown state `{1}`")]
    UnknownState(String, String),
    /// No transition path leads from the initial state to this state.
    #[error("state `{0}` cannot be reached from the initial state")]
    Unreachable(String),
    /// A permission condition names a key that is not registered.
    #[error("transition `{0}` needs unknown permission `{1}`")]
    UnknownPermission(String, String),
    /// A hook names a post-function no bundle registers.
    #[error("transition `{0}` runs unknown post-function `{1}`")]
    UnknownHook(String, String),
    /// A hook condition names a condition no bundle registers.
    #[error("transition `{0}` needs unknown condition `{1}`")]
    UnknownCondition(String, String),
    /// A feedback text that is blank, too long, uses an unknown or
    /// unclosed placeholder, or a second feedback on one transition.
    #[error(
        "transition `{0}` needs one feedback text of 1 to {MAX_FEEDBACK_CHARS} characters with only {{{{artifact}}}}, {{{{state}}}} and {{{{transition}}}}"
    )]
    BadFeedback(String),
}

/// What the definition may refer to besides itself: the registered
/// permission keys, post-function hooks and conditions.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    /// Registered permission keys.
    pub permissions: &'a [&'a str],
    /// Registered post-function hooks.
    pub hooks: &'a [&'a str],
    /// Registered hook conditions.
    pub conditions: &'a [&'a str],
}

impl Definition {
    /// Reads a definition from JSON, then checks it with [`Definition::problems`].
    ///
    /// # Errors
    ///
    /// Every problem found; a shape error alone when the JSON does not fit.
    pub fn parse(value: &Value, known: Known<'_>) -> Result<Self, Vec<DefinitionError>> {
        let definition: Self =
            serde_json::from_value(value.clone()).map_err(|error| vec![DefinitionError::Shape(error.to_string())])?;
        let problems = definition.problems(known);
        if problems.is_empty() {
            Ok(definition)
        } else {
            Err(problems)
        }
    }

    /// The state called `key`.
    #[must_use]
    pub fn state(&self, key: &str) -> Option<&State> {
        self.states.iter().find(|state| state.key == key)
    }

    /// The transition called `key`.
    #[must_use]
    pub fn transition(&self, key: &str) -> Option<&Transition> {
        self.transitions.iter().find(|transition| transition.key == key)
    }

    /// Every problem of the definition, in the order of the definition:
    /// limits, states, the initial state, transitions, reachability.
    #[must_use]
    pub fn problems(&self, known: Known<'_>) -> Vec<DefinitionError> {
        let mut problems = self.limit_problems();
        let keys = self.state_problems(&mut problems);
        let mut seen = BTreeSet::new();
        for transition in &self.transitions {
            named(&transition.key, &transition.label, &mut problems);
            if !seen.insert(transition.key.as_str()) {
                problems.push(DefinitionError::DuplicateTransition(transition.key.clone()));
            }
            transition_problems(transition, &keys, known, &mut problems);
        }
        if problems.is_empty() {
            let reached = self.reachable();
            problems.extend(
                self.states
                    .iter()
                    .filter(|state| !reached.contains(state.key.as_str()))
                    .map(|state| DefinitionError::Unreachable(state.key.clone())),
            );
        }
        problems
    }

    fn limit_problems(&self) -> Vec<DefinitionError> {
        let mut problems = Vec::new();
        if self.states.is_empty() {
            problems.push(DefinitionError::NoStates);
        }
        if self.states.len() > MAX_STATES {
            problems.push(DefinitionError::TooManyStates);
        }
        if self.transitions.len() > MAX_TRANSITIONS {
            problems.push(DefinitionError::TooManyTransitions);
        }
        problems
    }

    /// Checks the states and the initial state; returns the state keys.
    fn state_problems(&self, problems: &mut Vec<DefinitionError>) -> BTreeSet<&str> {
        let mut keys = BTreeSet::new();
        for state in &self.states {
            named(&state.key, &state.label, problems);
            if !keys.insert(state.key.as_str()) {
                problems.push(DefinitionError::DuplicateState(state.key.clone()));
            }
        }
        if !keys.contains(self.initial.as_str()) {
            problems.push(DefinitionError::UnknownInitial(self.initial.clone()));
        }
        keys
    }

    /// The states a document can reach from the initial state.
    fn reachable(&self) -> BTreeSet<&str> {
        let mut reached = BTreeSet::from([self.initial.as_str()]);
        loop {
            let before = reached.len();
            for transition in &self.transitions {
                if transition.from.is_empty() || transition.from.iter().any(|from| reached.contains(from.as_str())) {
                    reached.insert(transition.to.as_str());
                }
            }
            if reached.len() == before {
                return reached;
            }
        }
    }
}

fn named(key: &str, label: &str, problems: &mut Vec<DefinitionError>) {
    if !valid_key(key) {
        problems.push(DefinitionError::BadKey(key.to_owned()));
    }
    let chars = label.trim().chars().count();
    if chars == 0 || chars > MAX_LABEL_CHARS {
        problems.push(DefinitionError::BadLabel(key.to_owned()));
    }
}

fn transition_problems(
    transition: &Transition,
    states: &BTreeSet<&str>,
    known: Known<'_>,
    problems: &mut Vec<DefinitionError>,
) {
    for state in transition.from.iter().chain(std::iter::once(&transition.to)) {
        if !states.contains(state.as_str()) {
            problems.push(DefinitionError::UnknownState(transition.key.clone(), state.clone()));
        }
    }
    problems.extend(
        transition
            .conditions
            .iter()
            .filter_map(|condition| condition_problem(transition, condition, known)),
    );
    if feedback_problem(transition) {
        problems.push(DefinitionError::BadFeedback(transition.key.clone()));
    }
    for post in &transition.post_functions {
        match post {
            PostFunction::Hook { key } if !known.hooks.contains(&key.as_str()) => {
                problems.push(DefinitionError::UnknownHook(transition.key.clone(), key.clone()));
            }
            PostFunction::SetResolution { value } => {
                let chars = value.trim().chars().count();
                if chars == 0 || chars > MAX_LABEL_CHARS {
                    problems.push(DefinitionError::BadLabel(transition.key.clone()));
                }
            }
            _ => {}
        }
    }
}

/// The problem of one condition: a permission or hook condition nobody
/// registers.
fn condition_problem(transition: &Transition, condition: &Condition, known: Known<'_>) -> Option<DefinitionError> {
    match condition {
        Condition::Permission { key } if !known.permissions.contains(&key.as_str()) => {
            Some(DefinitionError::UnknownPermission(transition.key.clone(), key.clone()))
        }
        Condition::Hook { key } if !known.conditions.contains(&key.as_str()) => {
            Some(DefinitionError::UnknownCondition(transition.key.clone(), key.clone()))
        }
        _ => None,
    }
}

/// Whether `transition` has more than one feedback or a bad feedback text.
fn feedback_problem(transition: &Transition) -> bool {
    let messages: Vec<&String> = transition
        .post_functions
        .iter()
        .filter_map(|post| match post {
            PostFunction::Feedback { message } => Some(message),
            _ => None,
        })
        .collect();
    messages.len() > 1 || messages.iter().any(|message| !valid_feedback(message))
}

/// The placeholders of `text` (`{{name}}`), or `None` when a `{{` is not
/// closed.
fn placeholders(text: &str) -> Option<Vec<&str>> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let end = after.find("}}")?;
        found.push(after[..end].trim());
        rest = &after[end + 2..];
    }
    Some(found)
}

/// Whether `message` is a feedback text: 1 to [`MAX_FEEDBACK_CHARS`]
/// characters, only known and closed placeholders.
#[must_use]
pub fn valid_feedback(message: &str) -> bool {
    let chars = message.trim().chars().count();
    chars > 0
        && chars <= MAX_FEEDBACK_CHARS
        && placeholders(message).is_some_and(|names| names.iter().all(|name| FEEDBACK_PLACEHOLDERS.contains(name)))
}

/// `message` with its placeholders filled in: the artifact's ID, the
/// labels of the state reached and of the transition.
#[must_use]
pub fn feedback_text(message: &str, artifact: &str, state: &str, transition: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out.trim().to_owned();
        };
        match after[..end].trim() {
            "artifact" => out.push_str(artifact),
            "state" => out.push_str(state),
            "transition" => out.push_str(transition),
            other => {
                out.push_str("{{");
                out.push_str(other);
                out.push_str("}}");
            }
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}
