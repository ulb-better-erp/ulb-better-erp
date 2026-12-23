//! Append-only event log per artifact (#12, WI-04;
//! `okf/architecture/event-log.md`).
//!
//! Bundles call [`append`] when an artifact changes, in the platform or in
//! an external system such as GitLab; nobody appends through REST or MCP,
//! so a user cannot forge history. [`history`] shows an artifact's events
//! to whoever may see the artifact itself, as its resolver decides
//! (`crate::references`); an event's values only to whoever may see the
//! scope the artifact had when the event happened (#148, [`scopes`]). The
//! rules are in `ulb_core::events`; the database refuses every UPDATE,
//! DELETE and TRUNCATE of the table.

mod classes;
mod commands;
mod model;
pub mod scopes;

use std::collections::BTreeSet;

use laravel::db::{self, Json};
use laravel::model::create;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::Value;
use ulb_core::events::{self as rules, Actor, CheckedEvent, EventError, NewEvent};
use ulb_core::reference::RefId;

pub use model::ArtifactEvent;

use crate::references::{self, BadgeView};

/// Most events of one page of a history.
pub const PAGE: u64 = 50;

/// Why an event is not appended.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppendError {
    /// The event breaks a rule of `ulb_core::events`.
    #[error(transparent)]
    Rule(#[from] EventError),
    /// No artifact type is registered under the ID's prefix.
    #[error("no artifact type `{0}` is registered")]
    UnknownType(String),
    /// A time stamp cannot be stored.
    #[error("the time stamp is out of range")]
    Time,
    /// The type has scopes ([`scopes::ScopedType`]): every event names one.
    #[error("artifacts of type `{0}` have scopes: the event must name one")]
    ScopeMissing(String),
    /// The type has no scopes: its events name none.
    #[error("artifacts of type `{0}` have no scopes: the event must name none")]
    NoScopes(String),
    /// A field names a person but is not declared, or a person field
    /// holds something else than persons ([`persons`], #208).
    #[error(transparent)]
    PersonField(#[from] persons::PersonFieldError),
}

fn timestamp(milliseconds: i64) -> Result<Timestamp, AppendError> {
    Timestamp::from_millisecond(milliseconds).map_err(|_| AppendError::Time)
}

/// Appends `event` with the recording time of Laravel's clock. An event
/// whose source and external ID are stored already is not stored again:
/// the stored one is returned, so a repeated sync is harmless.
///
/// # Errors
///
/// `Ok(Err(..))` when the event breaks a rule or names an unregistered
/// type; a database error.
pub async fn append(event: NewEvent) -> laravel::Result<Result<ArtifactEvent, AppendError>> {
    let prefix = event.artifact.prefix().to_owned();
    if references::type_of(&prefix).is_none() {
        return Ok(Err(AppendError::UnknownType(prefix)));
    }
    match (scopes::of(&prefix).is_some(), event.scope.is_some()) {
        (true, false) => return Ok(Err(AppendError::ScopeMissing(prefix))),
        (false, true) => return Ok(Err(AppendError::NoScopes(prefix))),
        _ => {}
    }
    if let Err(error) = persons::check(&prefix, [event.before.as_ref(), event.after.as_ref()]) {
        return Ok(Err(error.into()));
    }
    let checked = match event.check(laravel::now().timestamp().as_millisecond()) {
        Ok(checked) => checked,
        Err(error) => return Ok(Err(error.into())),
    };
    let class = rules::LOCK_CLASS;
    let key = rules::lock_key(&checked.artifact);
    // One writer per artifact until the caller's transaction ends, so two
    // concurrent appends cannot both pass the continuity check (#148).
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock({class}, {key})")
            .statement()
            .await?;
        // On the heap: an append sits at the end of the deepest calls (a change,
        // its listeners, their transactions), which overflowed a thread's stack.
        Box::pin(store(checked)).await
    })
    .await
}

/// Stores a checked event under the artifact's lock: an external change
/// stored already is returned, a scope that does not continue the
/// artifact's is refused.
async fn store(checked: CheckedEvent) -> laravel::Result<Result<ArtifactEvent, AppendError>> {
    if let Some(external_id) = &checked.external_id
        && let Some(stored) = stored(&checked.source, external_id).await?
    {
        return Ok(Ok(stored));
    }
    let last = ArtifactEvent::query()
        .filter(
            ArtifactEvent::artifact_prefix.eq(checked.artifact.prefix())
                & ArtifactEvent::artifact_number.eq(checked.artifact.number()),
        )
        .order_by(ArtifactEvent::id.desc())
        .first()
        .await?;
    let current = last.as_ref().and_then(|last| {
        rules::scope_after(
            &last.action,
            last.scope.as_deref(),
            last.after.as_ref().map(|Json(value)| value),
        )
    });
    if let Err(error) = rules::check_continuity(current, &checked) {
        return Ok(Err(error.into()));
    }
    let (occurred_at, recorded_at) = match (timestamp(checked.occurred_at_ms), timestamp(checked.recorded_at_ms)) {
        (Ok(occurred_at), Ok(recorded_at)) => (occurred_at, recorded_at),
        _ => return Ok(Err(AppendError::Time)),
    };
    let CheckedEvent {
        artifact,
        actor,
        action,
        source,
        external_id,
        before,
        after,
        fields,
        scope,
        ..
    } = checked;
    let (actor_id, actor_name) = actor.columns();
    // A savepoint of its own, so a unique violation leaves the transaction
    // usable for reading the stored event.
    let created = db::transaction(async |_| {
        create!(ArtifactEvent {
            artifact_prefix: artifact.prefix().to_owned(),
            artifact_number: artifact.number(),
            actor_id,
            actor_name,
            action,
            source: source.clone(),
            external_id: external_id.clone(),
            occurred_at,
            recorded_at,
            before: before.map(Json),
            after: after.map(Json),
            fields: Json(fields),
            scope,
        })
        .await
    })
    .await;
    match (created, external_id) {
        (Ok(stored), _) => Ok(Ok(stored)),
        (Err(error), Some(external_id)) if db::is_unique_violation(&error) => {
            stored(&source, &external_id).await?.map(Ok).ok_or(error)
        }
        (Err(error), _) => Err(error),
    }
}

/// The stored event of `source` with `external_id`.
async fn stored(source: &str, external_id: &str) -> laravel::Result<Option<ArtifactEvent>> {
    ArtifactEvent::query()
        .filter(ArtifactEvent::source.eq(source) & ArtifactEvent::external_id.eq(external_id))
        .first()
        .await
}

/// Appends the move of `artifact` by `actor` from scope `from` into scope
/// `to` ([`rules::SCOPE_CHANGED`]). Bundles call it whenever an artifact of
/// a scoped type changes its space, unit or class; without it, the next
/// event in the new scope is refused ([`rules::check_continuity`]).
///
/// # Errors
///
/// As [`append`].
pub async fn moved(
    artifact: RefId,
    actor: Actor,
    from: &str,
    to: &str,
) -> laravel::Result<Result<ArtifactEvent, AppendError>> {
    append(NewEvent::scope_changed(artifact, actor, from, to)).await
}

/// Who caused an event, as the history shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActorView {
    /// An account of the platform.
    Account {
        /// The account's ID.
        id: u64,
    },
    /// A person known only to the source.
    External {
        /// The name the source tells.
        name: String,
    },
    /// The platform itself.
    System,
    /// An account the viewer may not see as a person (RCH-02, #163): the
    /// event shows that a person acted, not who.
    Hidden,
}

impl From<Actor> for ActorView {
    fn from(actor: Actor) -> Self {
        match actor {
            Actor::Account(id) => Self::Account { id },
            Actor::External(name) => Self::External { name },
            Actor::System => Self::System,
        }
    }
}

/// One event as the history shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventView {
    /// The event's ID; also the cursor of the next page.
    pub id: u64,
    /// Who.
    pub actor: ActorView,
    /// What, such as `status.changed`.
    pub action: String,
    /// Where, such as `platform` or `gitlab`.
    pub source: String,
    /// When it happened in its source (RFC 3339, UTC).
    pub occurred_at: String,
    /// When the platform recorded it (RFC 3339, UTC).
    pub recorded_at: String,
    /// The state before; `None` also when hidden.
    pub before: Option<Value>,
    /// The state after; `None` also when hidden.
    pub after: Option<Value>,
    /// Top-level fields that changed; shown even when the values are
    /// hidden.
    pub fields: Vec<String>,
    /// The viewer may not see the scope the artifact had at the time of
    /// the event, so `before` and `after` are left out (#148).
    pub values_hidden: bool,
}

impl EventView {
    /// The event as a viewer sees it: values only if `values` is true.
    fn of(event: ArtifactEvent, values: bool) -> Self {
        Self {
            id: event.id,
            actor: Actor::from_columns(event.actor_id, event.actor_name).into(),
            action: event.action,
            source: event.source,
            occurred_at: event.occurred_at.to_string(),
            recorded_at: event.recorded_at.to_string(),
            before: event.before.filter(|_| values).map(|Json(value)| value),
            after: event.after.filter(|_| values).map(|Json(value)| value),
            fields: event.fields.0,
            values_hidden: !values,
        }
    }
}

/// One page of an artifact's history, newest recorded first: an event
/// synced late from GitLab comes before older recordings even if it
/// happened earlier; `occurred_at` tells when it happened.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct History {
    /// The artifact's badge.
    pub badge: BadgeView,
    /// At most [`PAGE`] events, newest first.
    pub events: Vec<EventView>,
    /// Pass as `before` for the next page; `None` on the last page.
    pub next: Option<u64>,
}

/// The events of `id` that `user_id` may see, newest first, before the
/// event `before` when given. An artifact that does not exist and one the
/// viewer may not see give the same `None`.
///
/// # Errors
///
/// A database error.
pub async fn history(user_id: u64, id: &str, before: Option<u64>) -> laravel::Result<Option<History>> {
    let Ok(artifact) = id.parse::<RefId>() else {
        return Ok(None);
    };
    let Some(badge) = references::resolve_one(user_id, &artifact).await? else {
        return Ok(None);
    };
    let mut query = ArtifactEvent::query().filter(
        ArtifactEvent::artifact_prefix.eq(artifact.prefix()) & ArtifactEvent::artifact_number.eq(artifact.number()),
    );
    if let Some(before) = before {
        query = query.filter(ArtifactEvent::id.lt(before));
    }
    let mut rows = query.order_by(ArtifactEvent::id.desc()).limit(PAGE + 1).get().await?;
    let next = if rows.len() as u64 > PAGE {
        rows.truncate(usize::try_from(PAGE).unwrap_or(usize::MAX));
        rows.last().map(|event| event.id)
    } else {
        None
    };
    let scoped = scopes::of(artifact.prefix());
    let visible = match scoped {
        Some(kind) => visible_scopes(kind, user_id, &rows).await?,
        None => Vec::new(),
    };
    let mut events: Vec<EventView> = rows
        .into_iter()
        .map(|event| {
            let values = rules::values_visible(scoped.is_some(), event.scope.as_deref(), &visible);
            EventView::of(event, values)
        })
        .collect();
    hide_actors(user_id, &artifact, &mut events).await?;
    persons::hide(user_id, &artifact, &mut events).await?;
    Ok(Some(History { badge, events, next }))
}

/// RCH-02 (#163, #207): replaces every actor the viewer may not see as a
/// person by [`ActorView::Hidden`]. Seeing an artifact is not seeing who
/// works on it: the division may read a team's artifact without learning
/// who changed it.
///
/// * An account is named to whoever sees it as a person
///   (`crate::org::persons_seen_by`).
/// * A person of an external source that a bundle linked to an account
///   ([`identities::link`]) is that account, under the same rule.
/// * Any other external person is named only to whoever sees the persons
///   of the artifact's owning unit ([`owners`]); without an owning unit,
///   only to holders of `org.people.view` at the root.
///
/// Person fields in the values: [`persons`] (#208).
async fn hide_actors(viewer_id: u64, artifact: &RefId, events: &mut [EventView]) -> laravel::Result<()> {
    let external: BTreeSet<(String, String)> = events
        .iter()
        .filter_map(|event| match &event.actor {
            ActorView::External { name } => Some((event.source.clone(), name.clone())),
            _ => None,
        })
        .collect();
    let links = identities::linked(&external).await?;
    for event in events.iter_mut() {
        if let ActorView::External { name } = &event.actor
            && let Some(id) = links.get(&(event.source.clone(), name.clone()))
        {
            event.actor = ActorView::Account { id: *id };
        }
    }
    let accounts: BTreeSet<u64> = events
        .iter()
        .filter_map(|event| match event.actor {
            ActorView::Account { id } => Some(id),
            _ => None,
        })
        .collect();
    let seen = if accounts.is_empty() {
        BTreeSet::new()
    } else {
        crate::org::persons_seen_by(viewer_id, &accounts).await?
    };
    let unlinked = events
        .iter()
        .any(|event| matches!(event.actor, ActorView::External { .. }));
    let names_seen = unlinked && sees_owners_persons(viewer_id, artifact).await?;
    for event in events {
        let hidden = match event.actor {
            ActorView::Account { id } => !seen.contains(&id),
            ActorView::External { .. } => !names_seen,
            ActorView::System | ActorView::Hidden => false,
        };
        if hidden {
            event.actor = ActorView::Hidden;
        }
    }
    Ok(())
}

/// Whether `viewer_id` sees the persons of the unit that owns `artifact`
/// ([`owners`]); without an owning unit, whether they see persons without
/// a unit.
async fn sees_owners_persons(viewer_id: u64, artifact: &RefId) -> laravel::Result<bool> {
    let owner = match owners::of(artifact.prefix()) {
        Some(kind) => (kind.owner)(artifact.number()).await?,
        None => None,
    };
    crate::org::sees_persons_in(viewer_id, owner).await
}

/// The scopes of `rows` that `user_id` may see, as the type answers.
async fn visible_scopes(
    kind: &scopes::ScopedType,
    user_id: u64,
    rows: &[ArtifactEvent],
) -> laravel::Result<Vec<String>> {
    let mut asked: Vec<String> = rows.iter().filter_map(|event| event.scope.clone()).collect();
    asked.sort();
    asked.dedup();
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    (kind.visible)(scopes::ScopeLookup { user_id, scopes: asked }).await
}

// External persons (#207): links to accounts and owning units.
pub mod identities;
pub mod owners;
// Person fields in before and after (#208).
pub mod persons;

// GDPR redaction (#149). Kept at the end of the file, so the slices that
// extend this module do not edit the same lines.
mod console;
mod redact;

pub use redact::{MAINTENANCE_ROLE, RedactionRefused, redact};
