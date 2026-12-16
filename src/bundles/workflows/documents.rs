//! Documents on a workflow: any artifact whose type is bound to a
//! workflow (`crate::references`). A document starts in the initial state
//! of its workflow's newest version; its row is written with its first
//! transition and stays on that version. Who sees the artifact sees its
//! state; a transition runs only when the engine's [`check`] allows it.

use std::collections::BTreeSet;

use laravel::db;
use laravel::model::create;
use serde::Serialize;
use ulb_bundle_workflows::{
    Definition, Facts, Fields, Refusal, State, TransitionInput, Validator, apply, available, check, feedback,
};
use ulb_core::reference::RefId;
use ulb_core::registry as registry_rules;

use super::definitions::{definition_of, latest};
use super::{
    ConditionCall, FeedbackCall, HookCall, Workflow, WorkflowBinding, WorkflowDocument, WorkflowTransition,
    WorkflowVersion, condition, feedback_sink, hook,
};
use crate::org::load_tree;
use crate::references::{BadgeView, not_found};

/// Most history entries a document view shows, newest first.
pub const HISTORY_LIMIT: u64 = 50;

/// A person as the viewer may see them (RCH-02): `None` in the view when
/// the viewer may not see them as a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Person {
    pub id: u64,
    /// `None` for a deleted account.
    pub name: Option<String>,
}

/// A transition the viewer may start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TransitionView {
    pub key: String,
    pub label: String,
    pub to: String,
    /// The validator `comment`: the form asks for a comment.
    pub needs_comment: bool,
}

/// One transition the document went through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryView {
    pub transition: String,
    pub from: String,
    pub to: String,
    /// `None` when the viewer may not see the actor as a person.
    pub actor: Option<Person>,
    pub comment: Option<String>,
    /// RFC 3339.
    pub at: String,
}

/// The workflow a document runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkflowRef {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub version: u64,
}

/// A document's state as the viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocumentView {
    /// The artifact's badge.
    pub artifact: BadgeView,
    pub workflow: WorkflowRef,
    pub state: State,
    /// Every state of its version, in order.
    pub states: Vec<State>,
    /// Whether the document has an assignee, seen or not.
    pub assigned: bool,
    /// The assignee, when the viewer may see them.
    pub assignee: Option<Person>,
    pub resolution: Option<String>,
    /// What the viewer may start now.
    pub transitions: Vec<TransitionView>,
    /// Newest first, at most [`HISTORY_LIMIT`].
    pub history: Vec<HistoryView>,
}

/// An artifact the viewer sees, with its space.
struct Located {
    id: RefId,
    badge: BadgeView,
    space: Option<u64>,
}

/// The engine's view of one document: its row (none before its first
/// transition), its version and definition, its fields.
struct Loaded {
    row: Option<WorkflowDocument>,
    version: WorkflowVersion,
    definition: Definition,
    fields: Fields,
}

/// The artifact `artifact` if `user_id` sees it.
async fn locate(user_id: u64, artifact: &str) -> laravel::Result<Located> {
    let id: RefId = artifact.trim().parse().map_err(|_| not_found())?;
    let badge = crate::references::resolve(user_id, std::slice::from_ref(&id))
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let space = badge.space;
    Ok(Located { id, badge, space })
}

/// The space of artifact `artifact` for the switch check; `404` for an
/// artifact the caller does not see, as every door answers.
///
/// # Errors
///
/// `404`; a database error.
pub async fn space_of(user_id: u64, artifact: &str) -> laravel::Result<Option<u64>> {
    Ok(locate(user_id, artifact).await?.space)
}

async fn load(id: &RefId) -> laravel::Result<Loaded> {
    let row = WorkflowDocument::first_where(WorkflowDocument::artifact.eq(id.to_string())).await?;
    if let Some(row) = row {
        let version = WorkflowVersion::find(row.workflow_version_id)
            .await?
            .ok_or_else(|| laravel::abort_with(500, "a document without its version"))?;
        let definition = definition_of(&version)?;
        let fields = Fields {
            state: row.state.clone(),
            assignee: row.assignee_id,
            resolution: row.resolution.clone(),
        };
        return Ok(Loaded {
            row: Some(row),
            version,
            definition,
            fields,
        });
    }
    // A document that has not started runs on what its type's chooser picks
    // (a ticket's category, TKT-07), else on the workflow bound to its type.
    let chosen = match super::chooser(id.prefix()) {
        Some(chooser) => (chooser.choose)(id.number()).await?,
        None => None,
    };
    let workflow_id = match chosen {
        Some(workflow_id) => workflow_id,
        None => {
            WorkflowBinding::first_where(WorkflowBinding::artifact_type.eq(id.prefix()))
                .await?
                .ok_or_else(|| {
                    laravel::abort_with(404, format!("artifact type `{}` runs on no workflow", id.prefix()))
                })?
                .workflow_id
        }
    };
    let version = latest(workflow_id).await?;
    let definition = definition_of(&version)?;
    let fields = Fields {
        state: definition.initial.clone(),
        assignee: None,
        resolution: None,
    };
    Ok(Loaded {
        row: None,
        version,
        definition,
        fields,
    })
}

/// What the engine knows about `user_id` for `artifact` in `space`: the
/// permissions the definition's conditions name, held on the space's team
/// (on the root for an artifact of no space), the hook conditions it
/// names that hold (only while their bundle is on for the space), whether
/// they are its assignee, and whether they only read it: they see the
/// artifact but not its space, as a ticket's requester (#37).
async fn facts(
    user_id: u64,
    definition: &Definition,
    artifact: &RefId,
    space: Option<u64>,
    fields: &Fields,
) -> laravel::Result<Facts> {
    let mut named = BTreeSet::new();
    let mut hooked = BTreeSet::new();
    for condition in definition
        .transitions
        .iter()
        .flat_map(|transition| &transition.conditions)
    {
        match condition {
            ulb_bundle_workflows::Condition::Permission { key } => {
                named.insert(key.as_str());
            }
            ulb_bundle_workflows::Condition::Hook { key } => {
                hooked.insert(key.as_str());
            }
            ulb_bundle_workflows::Condition::Assignee {} => {}
        }
    }
    let mut permissions = BTreeSet::new();
    if !named.is_empty() {
        let tree = load_tree().await?;
        let unit = match space {
            Some(space_id) => crate::spaces::Space::find(space_id).await?.map(|space| space.team_id),
            None => tree.root(),
        };
        if let Some(unit) = unit {
            let actor = crate::roles::actor(user_id).await?;
            permissions = named
                .into_iter()
                .filter(|key| actor.holds(&tree, key, unit))
                .map(str::to_owned)
                .collect();
        }
    }
    let conditions = held_conditions(user_id, artifact, space, hooked).await?;
    let reader_only = match space {
        Some(space_id) => crate::spaces::require_visible(user_id, space_id).await.is_err(),
        None => false,
    };
    Ok(Facts {
        permissions,
        is_assignee: fields.assignee == Some(user_id),
        conditions,
        reader_only,
    })
}

/// The hook conditions of `keys` that hold for `user_id` on `artifact`.
/// One that no bundle registers (any more) or whose bundle is off for the
/// space never holds.
async fn held_conditions(
    user_id: u64,
    artifact: &RefId,
    space: Option<u64>,
    keys: BTreeSet<&str>,
) -> laravel::Result<BTreeSet<String>> {
    let mut held = BTreeSet::new();
    if keys.is_empty() {
        return Ok(held);
    }
    let switches = crate::registry::all_switches().await?;
    for key in keys {
        let Some(registered) = condition(key) else { continue };
        if !registry_rules::is_on(registered.bundle, space, &switches, &crate::registry::depends_on) {
            continue;
        }
        let call = ConditionCall {
            artifact: artifact.to_string(),
            space,
            actor_id: user_id,
        };
        if (registered.holds)(call).await? {
            held.insert(key.to_owned());
        }
    }
    Ok(held)
}

async fn persons(viewer_id: u64, ids: &BTreeSet<u64>) -> laravel::Result<Vec<Person>> {
    let seen = crate::org::persons_seen_by(viewer_id, ids).await?;
    let users = crate::models::User::query()
        .filter(crate::models::User::id.is_in(seen.iter().copied().collect::<Vec<_>>()))
        .get()
        .await?;
    Ok(seen
        .into_iter()
        .map(|id| Person {
            id,
            name: users.iter().find(|user| user.id == id).map(|user| user.name.clone()),
        })
        .collect())
}

/// The workflow state of artifact `artifact` as `user_id` sees it.
///
/// # Errors
///
/// `404` for an artifact the viewer does not see or whose type runs on no
/// workflow; a database error.
pub async fn document(user_id: u64, artifact: &str) -> laravel::Result<DocumentView> {
    let located = locate(user_id, artifact).await?;
    view(user_id, located).await
}

async fn view(user_id: u64, located: Located) -> laravel::Result<DocumentView> {
    let loaded = load(&located.id).await?;
    let facts = facts(user_id, &loaded.definition, &located.id, located.space, &loaded.fields).await?;
    let history = match &loaded.row {
        Some(row) => {
            WorkflowTransition::query()
                .filter(WorkflowTransition::workflow_document_id.eq(row.id))
                .order_by(WorkflowTransition::id.desc())
                .limit(HISTORY_LIMIT)
                .get()
                .await?
        }
        None => Vec::new(),
    };
    let mut ids: BTreeSet<u64> = history.iter().map(|entry| entry.actor_id).collect();
    ids.extend(loaded.fields.assignee);
    let seen = persons(user_id, &ids).await?;
    let person = |id: u64| seen.iter().find(|person| person.id == id).cloned();
    let workflow = Workflow::find(loaded.version.workflow_id)
        .await?
        .ok_or_else(|| laravel::abort_with(500, "a version without its workflow"))?;
    let state = loaded
        .definition
        .state(&loaded.fields.state)
        .cloned()
        .ok_or_else(|| laravel::abort_with(500, "a document in a state its version lacks"))?;
    Ok(DocumentView {
        artifact: located.badge,
        workflow: WorkflowRef {
            id: workflow.id,
            key: workflow.key,
            name: workflow.name,
            version: loaded.version.version,
        },
        transitions: available(&loaded.definition, &state.key, &facts)
            .into_iter()
            .map(|transition| TransitionView {
                key: transition.key.clone(),
                label: transition.label.clone(),
                to: transition.to.clone(),
                needs_comment: transition.validators.contains(&Validator::Comment {}),
            })
            .collect(),
        state,
        states: loaded.definition.states.clone(),
        assigned: loaded.fields.assignee.is_some(),
        assignee: loaded.fields.assignee.and_then(person),
        resolution: loaded.fields.resolution.clone(),
        history: history
            .into_iter()
            .map(|entry| HistoryView {
                actor: person(entry.actor_id),
                transition: entry.transition,
                from: entry.from_state,
                to: entry.to_state,
                comment: entry.comment,
                at: entry.created_at.to_string(),
            })
            .collect(),
    })
}

/// The answer when another transition changed the document first.
fn changed_meanwhile() -> laravel::Error {
    laravel::abort_with(409, "the document changed meanwhile; reload it")
}

/// The document's row, written in its initial state on its first
/// transition; `409` when another writer started it on another version or
/// moved it meanwhile.
async fn row_of(id: &RefId, loaded: &Loaded) -> laravel::Result<WorkflowDocument> {
    if let Some(row) = &loaded.row {
        return Ok(row.clone());
    }
    let (artifact, version, state, now) = (
        id.to_string(),
        loaded.version.id.cast_signed(),
        loaded.fields.state.as_str(),
        laravel::now().timestamp(),
    );
    db::query!(
        "INSERT INTO workflow_documents (artifact, workflow_version_id, state, created_at, updated_at)
         VALUES ({artifact}, {version}, {state}, {now}, {now}) ON CONFLICT (artifact) DO NOTHING"
    )
    .insert()
    .await?;
    let row = WorkflowDocument::first_where(WorkflowDocument::artifact.eq(id.to_string()))
        .await?
        .ok_or_else(|| laravel::abort_with(500, "the document row vanished"))?;
    if row.workflow_version_id != loaded.version.id || row.state != loaded.fields.state {
        return Err(changed_meanwhile());
    }
    Ok(row)
}

/// `user_id` runs transition `key` on artifact `artifact` with `comment`.
/// The state changes only from the state the check saw, so two parallel
/// transitions cannot both run; the post-function hooks and the feedback
/// to requesters (#39) run in the same database transaction, and an error
/// of one rolls all back. This is the one path for every transition: the
/// commands and any bundle that moves a document on its own (such as a
/// ticket following its work item, #51) call it, so feedback rules apply
/// alike.
///
/// # Errors
///
/// `404` for an artifact the caller does not see or whose type runs on no
/// workflow, `403` for a condition that does not hold, `422` for an
/// unknown transition, one that does not start from the state, or an input
/// a validator refuses, `409` when the document changed meanwhile; a
/// database error or a hook's error.
pub async fn transition(
    user_id: u64,
    artifact: &str,
    key: &str,
    comment: Option<String>,
) -> laravel::Result<DocumentView> {
    let located = locate(user_id, artifact).await?;
    let loaded = load(&located.id).await?;
    let facts = facts(user_id, &loaded.definition, &located.id, located.space, &loaded.fields).await?;
    let input = TransitionInput { comment };
    let transition = check(&loaded.definition, &loaded.fields.state, key, &facts, &input)
        .map_err(|refusal| laravel::abort_with(refusal.status(), refusal.to_string()))?;
    let (after, hooks) = apply(transition, &loaded.fields, user_id);
    let switches = crate::registry::all_switches().await?;
    let id = &located.id;
    let hooked: BTreeSet<&str> = transition
        .conditions
        .iter()
        .filter_map(|condition| match condition {
            ulb_bundle_workflows::Condition::Hook { key } => Some(key.as_str()),
            _ => None,
        })
        .collect();
    laravel::db::transaction(async |_tx| {
        // Hook conditions read other bundles' rows (approvals): checked
        // again inside the transaction, so a withdrawn approval between
        // the check and the write refuses the transition.
        let held = held_conditions(user_id, id, located.space, hooked.clone()).await?;
        if held.len() < hooked.len() {
            let refusal = Refusal::Condition(transition.key.clone(), "a condition of the workflow does not hold");
            return Err(laravel::abort_with(refusal.status(), refusal.to_string()));
        }
        let row = row_of(id, &loaded).await?;
        let (row_id, from, to, now) = (
            row.id.cast_signed(),
            loaded.fields.state.as_str(),
            after.state.as_str(),
            laravel::now().timestamp(),
        );
        let (assignee, resolution) = (after.assignee.map(u64::cast_signed), after.resolution.as_deref());
        let moved = db::query!(
            "UPDATE workflow_documents SET state = {to}, assignee_id = {assignee}, resolution = {resolution},
                 updated_at = {now} WHERE id = {row_id} AND state = {from}"
        )
        .update()
        .await?;
        if moved == 0 {
            return Err(changed_meanwhile());
        }
        create!(WorkflowTransition {
            workflow_document_id: row.id,
            transition: transition.key.clone(),
            from_state: loaded.fields.state.clone(),
            to_state: after.state.clone(),
            actor_id: user_id,
            comment: input.comment().map(str::to_owned)
        })
        .await?;
        for key in &hooks {
            let registered =
                hook(key).ok_or_else(|| laravel::abort_with(422, format!("post-function `{key}` is not available")))?;
            if registered.bundle == registry_rules::CORE
                || registry_rules::is_on(
                    registered.bundle,
                    located.space,
                    &switches,
                    &crate::registry::depends_on,
                )
            {
                (registered.run)(HookCall {
                    artifact: id.to_string(),
                    transition: transition.key.clone(),
                    from: loaded.fields.state.clone(),
                    to: after.state.clone(),
                    actor_id: user_id,
                })
                .await?;
            }
        }
        if let Some(text) = feedback(&loaded.definition, transition, &id.to_string())
            && let Some(sink) = feedback_sink(id.prefix())
            && registry_rules::is_on(sink.bundle, located.space, &switches, &crate::registry::depends_on)
        {
            (sink.run)(FeedbackCall {
                artifact: id.to_string(),
                text,
                actor_id: user_id,
            })
            .await?;
        }
        Ok(())
    })
    .await?;
    view(user_id, located).await
}
