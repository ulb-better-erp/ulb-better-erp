//! Flag "möglicherweise V4" stored and shown (#116, SEC-06;
//! `okf/architecture/zones.md`, `okf/architecture/v4-flag.md`).
//!
//! Any signed-in user flags an artifact they see; from that moment it is
//! hidden for every account without the review key `core.v4.review`,
//! including the user who flagged it. The review role lists the flagged
//! artifacts and deletes them or lowers their class. The rules are the
//! state machine `ulb_core::FlagState`; this module stores the state per
//! artifact ID, keeps every step with its actor and Laravel's clock in an
//! append-only audit that only the review role reads, writes the step into
//! the artifact's event log without naming who flagged (the reviewer's
//! decisions name the reviewer), and answers which numbers a viewer may
//! not see ([`hidden`]). `crate::references::resolve` calls it, so badges,
//! the references page, links and histories hide flagged artifacts for
//! every type; list queries of a type call [`hidden`] themselves (org
//! units: `crate::org`).

mod classes;
mod commands;
mod models;
mod page;

use std::collections::BTreeSet;

use laravel::db::{self, Json};
use laravel::model::{create, update};
use serde::Serialize;
use serde_json::json;
use ulb_core::events::{Actor as EventActor, NewEvent, PLATFORM};
use ulb_core::reference::RefId;
use ulb_core::{AuditEvent, FlagError, FlagState, InformationClass, Viewer};

pub use models::{V4Flag, V4FlagAudit};

use crate::events::log::ArtifactEvent;

use crate::org::load_tree;
use crate::references::{self, BadgeView};
use crate::roles::PermissionEntry;

/// The review key: see flagged artifacts, delete them, lower their class.
pub const REVIEW: &str = "core.v4.review";

inventory::submit! {
    PermissionEntry {
        key: REVIEW,
        root_only: true,
        description: "Review artifacts flagged as possibly V4: see them, delete them or lower their class \
            (only on roles of the root unit).",
    }
}

/// Transaction lock of every flag change (other keys: org 7, spaces 10).
const V4_FLAGS_LOCK: i64 = 116;

/// Artifact types that refuse flags, with the message. A flag hides an
/// artifact only through the doors that call [`hidden`]; a type whose doors
/// do not yet would stay readable while the review role believes it hidden.
/// Remove a type here when its doors check flags
/// (`tests/v4_flags_doors.rs` lists the types without doors).
const NOT_FLAGGABLE: &[(&str, &str)] = &[("CE", "catalog entries cannot be flagged yet (#860)")];

/// Why a flag step is refused; each maps to one HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The ID is malformed, unknown or hidden from the caller (404).
    NotFound,
    /// The caller lacks the review key (403).
    NotReviewer,
    /// The artifact is flagged already (409).
    AlreadyFlagged,
    /// The root unit of the organisation cannot be flagged: it would hide
    /// the whole organisation (422).
    Root,
    /// The class is not one the reviewer may lower to (422).
    Class(String),
    /// The type has no door that checks flags yet, so a flag would hide
    /// nothing; the text says why (422).
    NotFlaggable(&'static str),
}

impl Refusal {
    /// The HTTP error of the refusal, the same for REST, MCP and the forms.
    pub fn into_error(self) -> laravel::Error {
        match self {
            Self::NotFound => references::not_found(),
            Self::NotReviewer => laravel::abort_with(403, "only the review role decides on a V4 flag"),
            Self::AlreadyFlagged => laravel::abort_with(409, "the artifact is flagged already"),
            Self::Root => laravel::abort_with(422, "the root unit of the organisation cannot be flagged"),
            Self::Class(class) => laravel::abort_with(422, format!("the artifact cannot be lowered to `{class}`")),
            Self::NotFlaggable(why) => laravel::abort_with(422, why),
        }
    }
}

tokio::task_local! {
    /// Set while a command runs for a language model.
    static THROUGH_MODEL: ();
}

/// Runs `work` for a language model (the agent's tool calls, #1073): an
/// artifact flagged as possibly V4 is hidden in it for everyone, also for
/// a reviewer, so it reaches neither a provider nor an answer.
pub async fn through_model<F: std::future::Future>(work: F) -> F::Output {
    THROUGH_MODEL.scope((), work).await
}

/// Whether the current command runs inside [`through_model`]. A read that
/// shows text kept under an artifact without resolving it (a chat thread)
/// asks this and resolves the artifact first.
#[must_use]
pub fn for_model() -> bool {
    THROUGH_MODEL.try_with(|()| ()).is_ok()
}

/// Whether `user_id` holds the review key on the root unit. A technical
/// account never reviews, even with the key: its token feeds other systems
/// (Airflow's bronze layer, zone V3), and a flagged artifact must vanish
/// from them on their next run (B10 of `okf/architecture/bi-platform.md`).
///
/// # Errors
///
/// A database error.
pub async fn is_reviewer(user_id: u64) -> laravel::Result<bool> {
    if for_model() {
        return Ok(false);
    }
    let technical = crate::models::User::find(user_id)
        .await?
        .is_none_or(|user| user.account_kind() == crate::identity::account::AccountKind::Technical);
    if technical {
        return Ok(false);
    }
    let tree = load_tree().await?;
    let Some(root) = tree.root() else { return Ok(false) };
    Ok(crate::roles::actor(user_id).await?.holds(&tree, REVIEW, root))
}

/// The numbers among `numbers` of type `prefix` that `user_id` may not see
/// because of a flag: flagged ones for everyone but the review role,
/// deleted ones for everyone; and those whose class is above the reader's
/// clearance (CLS-02, `crate::references::classes::hidden`). Without a
/// flag or a class above V2 among them it reads no rights.
///
/// # Errors
///
/// A database error.
pub async fn hidden(user_id: u64, prefix: &str, numbers: &[u64]) -> laravel::Result<BTreeSet<u64>> {
    if numbers.is_empty() {
        return Ok(BTreeSet::new());
    }
    // CLS-02.9: an artefact above the reader's clearance hides like a
    // flagged one.
    let mut hidden = crate::references::classes::hidden(user_id, prefix, numbers).await?;
    let rows = V4Flag::query()
        .filter(V4Flag::artifact_prefix.eq(prefix) & V4Flag::artifact_number.is_in(numbers))
        .get()
        .await?;
    if rows.is_empty() {
        return Ok(hidden);
    }
    let viewer = Viewer {
        id: user_id,
        is_reviewer: is_reviewer(user_id).await?,
    };
    hidden.extend(
        rows.into_iter()
            .filter(|row| !state_of(row).visible_to(viewer))
            .map(|row| row.artifact_number),
    );
    Ok(hidden)
}

/// `404` (the answer for an unknown number) when the artifact `prefix`-`number`
/// is flagged or deleted for `user_id`. Every per-type door of a type calls
/// this, so a flagged artifact is as unreachable as the central resolver
/// makes it (#591).
///
/// # Errors
///
/// `404`; a database error.
pub async fn ensure_visible(user_id: u64, prefix: &str, number: u64) -> laravel::Result<()> {
    if hidden(user_id, prefix, &[number]).await?.is_empty() {
        Ok(())
    } else {
        Err(references::not_found())
    }
}

/// `rows` without the artifacts of type `prefix` that `user_id` may not see
/// because of a flag; `number` reads a row's number.
///
/// # Errors
///
/// A database error.
pub async fn retain_visible<T>(
    user_id: u64,
    prefix: &str,
    rows: Vec<T>,
    number: impl Fn(&T) -> u64,
) -> laravel::Result<Vec<T>> {
    let numbers: Vec<u64> = rows.iter().map(&number).collect();
    let hidden = hidden(user_id, prefix, &numbers).await?;
    if hidden.is_empty() {
        return Ok(rows);
    }
    Ok(rows.into_iter().filter(|row| !hidden.contains(&number(row))).collect())
}

fn state_of(row: &V4Flag) -> FlagState {
    FlagState::from_stored(&row.state, row.flagged_by)
}

/// One flagged artifact as the review list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlagView {
    /// The artifact's ID, such as `ORG-3`.
    pub reference: String,
    /// Its badge, if the reviewer may see the artifact under its own
    /// rules; `None` when it lies outside the reviewer's sight.
    pub badge: Option<BadgeView>,
    /// When, as RFC 3339.
    pub flagged_at: String,
    /// The classes the reviewer may lower it to.
    pub lower_to: Vec<&'static str>,
}

/// Every flagged artifact, oldest flag first, for the review role. Who
/// flagged is not shown: the flagger stays anonymous to the review, and
/// the audit keeps the account for an investigation [D].
///
/// # Errors
///
/// `Ok(Err(NotReviewer))` without the review key; a database error.
pub async fn flagged(user_id: u64) -> laravel::Result<Result<Vec<FlagView>, Refusal>> {
    if !is_reviewer(user_id).await? {
        return Ok(Err(Refusal::NotReviewer));
    }
    let rows = V4Flag::query()
        .filter(V4Flag::state.eq(FlagState::Flagged { by: 0 }.stored().unwrap_or_default()))
        .order_by(V4Flag::id)
        .get()
        .await?;
    let ids: Vec<RefId> = rows
        .iter()
        .filter_map(|row| RefId::new(&row.artifact_prefix, row.artifact_number).ok())
        .collect();
    // One resolve per page of IDs, not one per flag.
    let mut badges = Vec::new();
    for chunk in ids.chunks(ulb_core::reference::MAX_RESOLVE) {
        badges.extend(references::resolve(user_id, chunk).await?);
    }
    let mut views = Vec::with_capacity(rows.len());
    for row in rows {
        let Ok(id) = RefId::new(&row.artifact_prefix, row.artifact_number) else {
            continue;
        };
        let reference = id.to_string();
        let badge = badges.iter().find(|badge| badge.id == reference).cloned();
        views.push(FlagView {
            reference,
            badge,
            flagged_at: row.created_at.to_string(),
            lower_to: lower_choices(&id).into_iter().map(InformationClass::label).collect(),
        });
    }
    Ok(Ok(views))
}

/// The classes an artifact of the type of `id` may be lowered to in this
/// zone; none for a type that is no longer registered.
fn lower_choices(id: &RefId) -> Vec<InformationClass> {
    references::type_of(id.prefix())
        .map(|kind| FlagState::lower_choices(kind.class, crate::zones::ZONE))
        .unwrap_or_default()
}

/// Whether `user_id` may flag the unit `unit`: the chart shows every unit
/// to every account, so sight alone would let anyone hide any department
/// with all it owns (#992). A unit is flagged from inside it or from above.
///
/// # Errors
///
/// A database error.
pub async fn may_flag_unit(user_id: u64, tree: &ulb_core::org::OrgTree, unit: u64) -> laravel::Result<bool> {
    Ok(tree.can_manage(&crate::org::units_of(user_id).await?, unit))
}

/// Whether the page of `reference` offers `user_id` the flag button: not
/// for a unit they could not flag, and not for the root.
///
/// # Errors
///
/// A database error.
pub async fn offers_flag(user_id: u64, reference: &str) -> laravel::Result<bool> {
    let Ok(id) = reference.parse::<RefId>() else {
        return Ok(false);
    };
    if id.prefix() != "ORG" {
        return Ok(true);
    }
    let tree = load_tree().await?;
    Ok(tree.root() != Some(id.number()) && may_flag_unit(user_id, &tree, id.number()).await?)
}

/// `user_id` flags the artifact `reference` as possibly V4. They must see
/// it, and a unit only from inside it or from above; it is hidden at
/// once, for them too.
///
/// # Errors
///
/// `Ok(Err(..))` for a refused flag; a database error.
pub async fn flag(user_id: u64, reference: &str) -> laravel::Result<Result<String, Refusal>> {
    let Ok(id) = reference.trim().parse::<RefId>() else {
        return Ok(Err(Refusal::NotFound));
    };
    if references::resolve_one(user_id, &id).await?.is_none() {
        return Ok(Err(Refusal::NotFound));
    }
    // After the resolve: an unknown or hidden ID stays a 404, so the refusal
    // does not tell whether it exists.
    if let Some((_, why)) = NOT_FLAGGABLE.iter().find(|(prefix, _)| *prefix == id.prefix()) {
        return Ok(Err(Refusal::NotFlaggable(why)));
    }
    if id.prefix() == "ORG" {
        let tree = load_tree().await?;
        if tree.root() == Some(id.number()) {
            return Ok(Err(Refusal::Root));
        }
        if !may_flag_unit(user_id, &tree, id.number()).await? {
            return Ok(Err(Refusal::NotFound));
        }
    }
    locked(async || {
        let row = row_of(&id).await?;
        let state = row.as_ref().map_or(FlagState::Clear, state_of);
        let (next, event) = match state.flag(user_id) {
            Ok(step) => step,
            Err(_) => return Ok(Err(Refusal::AlreadyFlagged)),
        };
        create!(V4Flag {
            artifact_prefix: id.prefix().to_owned(),
            artifact_number: id.number(),
            state: next.stored().unwrap_or_default().to_owned(),
            flagged_by: user_id,
            decided_by: None
        })
        .await?;
        record(&id, event).await?;
        Ok(Ok(id.to_string()))
    })
    .await
}

/// The reviewer `user_id` deletes the flagged artifact: it stays hidden
/// for everyone. Removing the artifact's own data is the type's part
/// (follow-up), the flag keeps it out of sight until then.
///
/// # Errors
///
/// `Ok(Err(..))` for a refused step; a database error.
pub async fn delete(user_id: u64, reference: &str) -> laravel::Result<Result<String, Refusal>> {
    review(user_id, reference, None).await
}

/// The reviewer `user_id` lowers the flagged artifact to `class`: the flag
/// is gone and the artifact is visible again under its normal rules.
///
/// # Errors
///
/// `Ok(Err(..))` for a refused step; a database error.
pub async fn lower(user_id: u64, reference: &str, class: &str) -> laravel::Result<Result<String, Refusal>> {
    review(user_id, reference, Some(class)).await
}

async fn review(user_id: u64, reference: &str, lower_to: Option<&str>) -> laravel::Result<Result<String, Refusal>> {
    let viewer = Viewer {
        id: user_id,
        is_reviewer: is_reviewer(user_id).await?,
    };
    if !viewer.is_reviewer {
        return Ok(Err(Refusal::NotReviewer));
    }
    let Ok(id) = reference.trim().parse::<RefId>() else {
        return Ok(Err(Refusal::NotFound));
    };
    locked(async || {
        let Some(mut row) = row_of(&id).await? else {
            return Ok(Err(Refusal::NotFound));
        };
        let state = state_of(&row);
        if !matches!(state, FlagState::Flagged { .. }) {
            return Ok(Err(Refusal::NotFound));
        }
        let class = match lower_to {
            None => None,
            Some(text) => match text.parse::<InformationClass>() {
                Ok(class) if lower_choices(&id).contains(&class) => Some(class),
                _ => return Ok(Err(Refusal::Class(text.to_owned()))),
            },
        };
        let step = match class {
            None => state.delete(viewer),
            Some(class) => state.lower(viewer, class, crate::zones::ZONE),
        };
        let (next, event) = match step {
            Ok(step) => step,
            Err(FlagError::ClassRefused(class)) => return Ok(Err(Refusal::Class(class.label().to_owned()))),
            Err(_) => return Ok(Err(Refusal::NotFound)),
        };
        match next.stored() {
            Some(stored) => {
                update!(row {
                    state: stored,
                    decided_by: Some(user_id)
                })
                .await?;
            }
            None => {
                row.delete().await?;
            }
        }
        record(&id, event).await?;
        Ok(Ok(id.to_string()))
    })
    .await
}

async fn row_of(id: &RefId) -> laravel::Result<Option<V4Flag>> {
    V4Flag::query()
        .filter(V4Flag::artifact_prefix.eq(id.prefix()) & V4Flag::artifact_number.eq(id.number()))
        .first()
        .await
}

/// Keeps the step in the audit with its actor and Laravel's clock, and in
/// the artifact's event log. The history is read by everyone who sees the
/// artifact, so a flag is logged as the platform's step: who flagged stays
/// with the review role.
async fn record(id: &RefId, event: AuditEvent) -> laravel::Result<()> {
    create!(V4FlagAudit {
        artifact_prefix: id.prefix().to_owned(),
        artifact_number: id.number(),
        action: event.action().to_owned(),
        actor_id: event.actor(),
        class: event.lowered_to().map(|class| class.label().to_owned()),
        recorded_at: laravel::now()
    })
    .await?;
    let (actor, before, after) = match event {
        AuditEvent::Flagged { .. } => (
            EventActor::System,
            json!({ "v4_flag": "clear" }),
            json!({ "v4_flag": "flagged" }),
        ),
        AuditEvent::Deleted { by } => (
            EventActor::Account(by),
            json!({ "v4_flag": "flagged" }),
            json!({ "v4_flag": "deleted" }),
        ),
        AuditEvent::Lowered { by, to } => (
            EventActor::Account(by),
            json!({ "v4_flag": "flagged" }),
            json!({ "v4_flag": "clear", "class": to.label() }),
        ),
    };
    // A type with scopes (#148) logs every event in the artifact's current
    // scope; without an earlier event there is none, and the audit alone
    // keeps the step.
    let scope = if crate::events::log::scopes::of(id.prefix()).is_some() {
        match current_scope(id).await? {
            Some(scope) => Some(scope),
            None => return Ok(()),
        }
    } else {
        None
    };
    crate::events::log::append(NewEvent {
        artifact: id.clone(),
        scope,
        actor,
        action: event.action().to_owned(),
        source: PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        before: Some(before),
        after: Some(after),
    })
    .await?
    .map_err(|error| laravel::abort_with(500, error.to_string()))?;
    Ok(())
}

/// The scope the artifact is in after its last event, if any.
async fn current_scope(id: &RefId) -> laravel::Result<Option<String>> {
    let last = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq(id.prefix()) & ArtifactEvent::artifact_number.eq(id.number()))
        .order_by(ArtifactEvent::id.desc())
        .first()
        .await?;
    Ok(last.and_then(|last| {
        ulb_core::events::scope_after(
            &last.action,
            last.scope.as_deref(),
            last.after.as_ref().map(|Json(value)| value),
        )
        .map(ToOwned::to_owned)
    }))
}

/// Runs a change under one transaction-level lock, so two flags of the
/// same artifact or a flag and a review cannot interleave.
async fn locked<T: Send>(change: impl AsyncFnOnce() -> laravel::Result<T> + Send) -> laravel::Result<T> {
    let key = V4_FLAGS_LOCK;
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        change().await
    })
    .await
}
