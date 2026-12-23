//! Lowering an artefact's class below its default (CLS-02.7, #707): whoever
//! may edit the artefact asks, with a reason; a second person who may edit
//! it approves, and only then the class goes down. The request table
//! follows the class requests of the catalog (CLS-01.7) [V]. At most one
//! request waits per artefact; decided ones stay as the record.

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Serialize;
use ulb_core::{Classified, InformationClass};

use super::classes::{ClassView, Target, target, view, write_class};

/// Longest reason, in characters.
pub const MAX_REASON: usize = 1000;

const WAITING: &str = "waiting";

/// One lowering request.
#[model(table = "artifact_class_requests")]
pub struct ArtifactClassRequest {
    pub id: u64,
    pub artifact_prefix: String,
    pub artifact_number: u64,
    pub class: String,
    pub reason: String,
    pub status: String,
    pub requested_by: u64,
    pub decided_by: Option<u64>,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A request names an artefact, a class and why: intranet data [D], like
/// the class row. The request of a V3 artefact exists only in zone V3.
impl Classified for ArtifactClassRequest {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A lowering that waits, as who may edit the artefact sees it: what it
/// asks for and why, and whether the viewer asked. It names no person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Waiting {
    /// Named when approving, so the approver approves exactly this one.
    pub id: u64,
    pub class: String,
    pub reason: String,
    /// Whether the viewer asked (and so cannot approve).
    pub own: bool,
    pub requested_at: String,
}

/// The lowering of artefact `reference` that waits, for `viewer_id`, who
/// may edit it: only editors see a lowering, its reason and whether they
/// asked.
///
/// # Errors
///
/// `404` for an artefact the viewer does not see; `403` without the right
/// to edit; a database error.
pub async fn waiting(viewer_id: u64, reference: &str) -> laravel::Result<Option<Waiting>> {
    let (kind, number) = super::classes::classed_reference(reference)?;
    crate::v4_flags::ensure_visible(viewer_id, kind.prefix, number).await?;
    if !(kind.may_edit)(viewer_id, number).await? {
        return Err(laravel::abort(403));
    }
    let Some(request) = open(kind.prefix, number).await? else {
        return Ok(None);
    };
    Ok(Some(Waiting {
        id: request.id,
        class: request.class,
        reason: request.reason,
        own: request.requested_by == viewer_id,
        requested_at: request.created_at.to_string(),
    }))
}

async fn open(prefix: &str, number: u64) -> laravel::Result<Option<ArtifactClassRequest>> {
    ArtifactClassRequest::query()
        .filter(
            ArtifactClassRequest::artifact_prefix.eq(prefix)
                & ArtifactClassRequest::artifact_number.eq(number)
                & ArtifactClassRequest::status.eq(WAITING),
        )
        .first()
        .await
}

/// The trimmed reason.
///
/// # Errors
///
/// `422` when empty or longer than [`MAX_REASON`].
pub fn check_reason(reason: Option<&str>) -> laravel::Result<String> {
    let reason = reason.unwrap_or_default().trim();
    if reason.is_empty() {
        return Err(laravel::abort_with(
            422,
            "reason: lowering below the default needs a reason",
        ));
    }
    if reason.chars().count() > MAX_REASON {
        return Err(laravel::abort_with(
            422,
            format!("reason: at most {MAX_REASON} characters"),
        ));
    }
    Ok(reason.to_owned())
}

fn changed_meanwhile() -> laravel::Error {
    laravel::abort_with(409, "the lowering changed meanwhile: read it again")
}

/// Why a lowering cannot be asked for in `target` at all.
fn refuse_in_secret_space(target: &Target) -> laravel::Result<()> {
    if target.secret_space {
        return Err(laravel::abort_with(422, "class: a V3 space keeps everything in it V3"));
    }
    Ok(())
}

/// `user_id` asks to lower artefact `reference` to `class`, below its
/// default, for `reason`. Nothing changes until a second person approves.
///
/// # Errors
///
/// `404` for an artefact the user does not see; `403` without the right to
/// edit; `422` for a class not below the default, a missing reason or in a
/// V3 space; `409` while another lowering waits; a database error.
pub async fn request(user_id: u64, reference: &str, class: &str, reason: Option<&str>) -> laravel::Result<ClassView> {
    let target = target(user_id, reference, class).await?;
    if target.wanted >= target.default {
        return Err(laravel::abort_with(
            422,
            format!("class: {} is not below the default {}", target.wanted, target.default),
        ));
    }
    refuse_in_secret_space(&target)?;
    let reason = check_reason(reason)?;
    let (prefix, number, wanted) = (target.kind.prefix, target.number, target.wanted.to_string());
    let now = laravel::now().timestamp();
    let stored = db::query!(
        "INSERT INTO artifact_class_requests \
            (artifact_prefix, artifact_number, class, reason, status, requested_by, created_at, updated_at) \
         VALUES ({prefix}, {number}, {wanted}, {reason}, 'waiting', {user_id}, {now}, {now}) \
         ON CONFLICT (artifact_prefix, artifact_number) WHERE status = 'waiting' DO NOTHING"
    )
    .statement()
    .await?
    .rows_affected();
    if stored == 0 {
        return Err(laravel::abort_with(409, "class: a lowering already waits for approval"));
    }
    view(prefix, number).await
}

/// `approver_id` approves lowering `request_id` of `reference`, the one
/// that waits: the class goes down. The approver is a second person who may
/// edit the artefact, and names the request they read, so a request
/// withdrawn and asked anew in between is not approved unseen.
///
/// # Errors
///
/// `404` for an artefact the approver does not see or without a waiting
/// lowering; `403` without the right to edit or for the person who asked;
/// `409` when `request_id` is not the lowering that waits; `422` when the
/// lowering no longer fits (the space became V3, the class is no longer
/// admitted); a database error. Seeing the artefact is the clearance for
/// its class.
pub async fn approve(approver_id: u64, reference: &str, request_id: u64) -> laravel::Result<ClassView> {
    let (kind, number) = super::classes::classed_reference(reference)?;
    crate::v4_flags::ensure_visible(approver_id, kind.prefix, number).await?;
    // The right first: who may not edit learns nothing of a lowering.
    if !(kind.may_edit)(approver_id, number).await? {
        return Err(laravel::abort(403));
    }
    let request = open(kind.prefix, number)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "no lowering waits for this artefact"))?;
    let target = target(approver_id, reference, &request.class).await?;
    if request.requested_by == approver_id {
        return Err(laravel::abort_with(403, "a second person approves a lowering"));
    }
    if request.id != request_id {
        return Err(changed_meanwhile());
    }
    refuse_in_secret_space(&target)?;
    let (id, now) = (request.id, laravel::now().timestamp());
    db::transaction(async |_| {
        let taken = db::query!(
            "UPDATE artifact_class_requests SET status = 'approved', decided_by = {approver_id}, \
                decided_at = now(), updated_at = {now} \
             WHERE id = {id} AND status = 'waiting'"
        )
        .statement()
        .await?
        .rows_affected();
        if taken == 0 {
            return Err(changed_meanwhile());
        }
        write_class(&target, target.wanted).await
    })
    .await?;
    view(kind.prefix, number).await
}

/// `user_id`, who may edit artefact `reference`, withdraws the lowering
/// that waits.
///
/// # Errors
///
/// `404` for an artefact the user does not see or without a waiting
/// lowering; `403` without the right to edit; a database error.
pub async fn withdraw(user_id: u64, reference: &str) -> laravel::Result<ClassView> {
    let (kind, number) = super::classes::classed_reference(reference)?;
    crate::v4_flags::ensure_visible(user_id, kind.prefix, number).await?;
    if !(kind.may_edit)(user_id, number).await? {
        return Err(laravel::abort(403));
    }
    let (prefix, now) = (kind.prefix, laravel::now().timestamp());
    let taken = db::query!(
        "UPDATE artifact_class_requests SET status = 'withdrawn', decided_by = {user_id}, \
            decided_at = now(), updated_at = {now} \
         WHERE artifact_prefix = {prefix} AND artifact_number = {number} AND status = 'waiting'"
    )
    .statement()
    .await?
    .rows_affected();
    if taken == 0 {
        return Err(laravel::abort_with(404, "no lowering waits for this artefact"));
    }
    view(prefix, number).await
}

/// A class set directly replaces the lowering of `prefix`-`number` that
/// waits, in the caller's transaction.
///
/// # Errors
///
/// A database error.
pub async fn supersede(prefix: &str, number: u64) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::query!(
        "UPDATE artifact_class_requests SET status = 'superseded', updated_at = {now} \
         WHERE artifact_prefix = {prefix} AND artifact_number = {number} AND status = 'waiting'"
    )
    .statement()
    .await?;
    Ok(())
}
