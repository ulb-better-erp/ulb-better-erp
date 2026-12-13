//! Approvals of documents: which rules apply to an artifact, which have an
//! approval, who may approve now, and the workflow condition
//! `approvals.approved`. An approval counts only while its approver did
//! not write the document: who writes after approving loses the approval
//! (four-eyes rule, ANF-04).

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use ulb_bundle_approvals::{self as rules, CONDITION, Rule};
use ulb_core::reference::RefId;

use super::{Approval, ApprovalRule, KEY, writer_source};
use crate::bundles::workflows::{ConditionCall, ConditionFuture, ConditionHook};
use crate::org::{load_tree, units_of};
use crate::references::{BadgeView, not_found};
use crate::roles::{Role, RoleAssignment};

inventory::submit! {
    ConditionHook {
        key: CONDITION,
        bundle: KEY,
        description: "Every approval rule that applies to the document has an approval of someone who did not write it.",
        holds: holds_approved,
    }
}

fn holds_approved(call: ConditionCall) -> ConditionFuture {
    Box::pin(async move { is_approved(&call.artifact, call.space).await })
}

/// A person as the viewer may see them (RCH-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Person {
    pub id: u64,
    /// `None` for a deleted account.
    pub name: Option<String>,
}

/// One approval as the viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovalView {
    /// `None` when the viewer may not see the approver as a person.
    pub approver: Option<Person>,
    /// RFC 3339.
    pub at: String,
}

/// One rule that applies to the document, and its approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleState {
    pub rule_id: u64,
    /// The role's name, `None` when the viewer does not see its owner.
    pub role: Option<String>,
    pub artifact_type: Option<String>,
    pub space_id: Option<u64>,
    /// The approval that counts, if any.
    pub approval: Option<ApprovalView>,
}

/// A document's approvals as the viewer sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusView {
    pub artifact: BadgeView,
    /// Whether its type names its writers, so it can be approved at all.
    pub approvable: bool,
    /// Every applicable rule has an approval that counts.
    pub approved: bool,
    /// Whether the viewer may approve now.
    pub may_approve: bool,
    /// The rules that apply, in the order they were added.
    pub rules: Vec<RuleState>,
}

/// What is known about one document for one viewer.
struct Known {
    id: RefId,
    badge: BadgeView,
    approvable: bool,
    applicable: Vec<Rule>,
    /// The approvals of the document that count, by rule.
    counting: Vec<Approval>,
    /// Approvals of writers: they no longer count.
    stale: Vec<Approval>,
    writers: BTreeSet<u64>,
}

impl Known {
    fn given(&self) -> BTreeSet<u64> {
        self.counting.iter().map(|approval| approval.approval_rule_id).collect()
    }

    fn rules(&self) -> Vec<&Rule> {
        self.applicable.iter().collect()
    }
}

fn rule_of(row: &ApprovalRule) -> Rule {
    Rule {
        id: row.id,
        role_id: row.role_id,
        artifact_type: row.artifact_type.clone(),
        space_id: row.space_id,
    }
}

/// The rules that apply to a document of `id`'s type in `space`, or none
/// when the type names no writers.
async fn applicable(id: &RefId, space: Option<u64>) -> laravel::Result<(bool, Vec<Rule>)> {
    if writer_source(id.prefix()).is_none() {
        return Ok((false, Vec::new()));
    }
    let all: Vec<Rule> = ApprovalRule::query()
        .order_by(ApprovalRule::id)
        .get()
        .await?
        .iter()
        .map(rule_of)
        .collect();
    let applying = rules::applicable(&all, id.prefix(), space)
        .into_iter()
        .cloned()
        .collect();
    Ok((true, applying))
}

/// The accounts that wrote the document, from its type's writer source.
async fn writers_of(id: &RefId) -> laravel::Result<BTreeSet<u64>> {
    match writer_source(id.prefix()) {
        Some(source) => (source.writers)(id.number()).await,
        None => Ok(BTreeSet::new()),
    }
}

/// The approvals of `artifact` under `applicable`, split into those that
/// count and those of writers.
async fn approvals_of(
    artifact: &str,
    applicable: &[Rule],
    writers: &BTreeSet<u64>,
) -> laravel::Result<(Vec<Approval>, Vec<Approval>)> {
    let rule_ids: Vec<u64> = applicable.iter().map(|rule| rule.id).collect();
    if rule_ids.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let rows = Approval::query()
        .filter(Approval::artifact.eq(artifact) & Approval::approval_rule_id.is_in(rule_ids))
        .order_by(Approval::id)
        .get()
        .await?;
    Ok(rows.into_iter().partition(|row| !writers.contains(&row.approver_id)))
}

async fn known(user_id: u64, artifact: &str) -> laravel::Result<Known> {
    let id: RefId = artifact.trim().parse().map_err(|_| not_found())?;
    let badge = crate::references::resolve(user_id, std::slice::from_ref(&id))
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let (approvable, applicable) = applicable(&id, badge.space).await?;
    let writers = writers_of(&id).await?;
    let (counting, stale) = approvals_of(&id.to_string(), &applicable, &writers).await?;
    Ok(Known {
        id,
        badge,
        approvable,
        applicable,
        counting,
        stale,
        writers,
    })
}

/// The roles `user_id` holds where a document of `space` lives: on the
/// space's team, on the root for a document of no space.
async fn roles_held(user_id: u64, space: Option<u64>) -> laravel::Result<BTreeSet<u64>> {
    let tree = load_tree().await?;
    let target = match space {
        Some(space_id) => crate::spaces::Space::find(space_id).await?.map(|space| space.team_id),
        None => tree.root(),
    };
    let Some(target) = target else {
        return Ok(BTreeSet::new());
    };
    let assignments = RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(user_id))
        .get()
        .await?;
    let role_ids: Vec<u64> = assignments.iter().map(|assignment| assignment.role_id).collect();
    let roles = Role::query().filter(Role::id.is_in(role_ids)).get().await?;
    let grants: Vec<rules::RoleGrant> = assignments
        .iter()
        .filter_map(|assignment| {
            let role = roles.iter().find(|role| role.id == assignment.role_id)?;
            Some(rules::RoleGrant {
                role_id: role.id,
                scope: assignment.org_unit_id,
                owner: role.org_unit_id,
            })
        })
        .collect();
    let units = units_of(user_id).await?;
    Ok(rules::roles_held(&tree, &units, &grants, target))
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

async fn view(user_id: u64, known: Known) -> laravel::Result<StatusView> {
    let given = known.given();
    let held = roles_held(user_id, known.badge.space).await?;
    let may_approve = rules::approve(&known.rules(), &given, &held, known.writers.contains(&user_id)).is_ok();
    let approvers: BTreeSet<u64> = known.counting.iter().map(|approval| approval.approver_id).collect();
    let seen = persons(user_id, &approvers).await?;
    let tree = load_tree().await?;
    let units = units_of(user_id).await?;
    let role_ids: Vec<u64> = known.applicable.iter().map(|rule| rule.role_id).collect();
    let roles = Role::query().filter(Role::id.is_in(role_ids)).get().await?;
    let states = known
        .applicable
        .iter()
        .map(|rule| RuleState {
            rule_id: rule.id,
            role: roles
                .iter()
                .find(|role| role.id == rule.role_id && tree.can_see(&units, role.org_unit_id))
                .map(|role| role.name.clone()),
            artifact_type: rule.artifact_type.clone(),
            space_id: rule.space_id,
            approval: known
                .counting
                .iter()
                .find(|approval| approval.approval_rule_id == rule.id)
                .map(|approval| ApprovalView {
                    approver: seen.iter().find(|person| person.id == approval.approver_id).cloned(),
                    at: approval.created_at.to_string(),
                }),
        })
        .collect();
    Ok(StatusView {
        approved: rules::approved(&known.rules(), &given),
        artifact: known.badge,
        approvable: known.approvable,
        may_approve,
        rules: states,
    })
}

/// The approvals of artifact `artifact` as `user_id` sees them.
///
/// # Errors
///
/// `404` for an artifact the viewer does not see; a database error.
pub async fn status(user_id: u64, artifact: &str) -> laravel::Result<StatusView> {
    let known = known(user_id, artifact).await?;
    view(user_id, known).await
}

/// `user_id` approves artifact `artifact` under every applicable rule
/// still open whose role they hold. Approvals of writers are replaced;
/// each approval is one `ON CONFLICT` statement, so two approvers of one
/// rule at the same moment get one approval and one `409`.
///
/// # Errors
///
/// `404` for an artifact the caller does not see; `422` for a type that
/// names no writers or a document no rule applies to; `403` for a writer
/// of the document or without a role of an open rule; `409` when nothing
/// is left to approve; a database error.
pub async fn approve(user_id: u64, artifact: &str) -> laravel::Result<StatusView> {
    let known = known(user_id, artifact).await?;
    if !known.approvable {
        return Err(laravel::abort_with(
            422,
            format!("documents of type `{}` cannot be approved", known.id.prefix()),
        ));
    }
    let held = roles_held(user_id, known.badge.space).await?;
    let given = known.given();
    let mine: Vec<u64> = rules::approve(&known.rules(), &given, &held, known.writers.contains(&user_id))
        .map_err(|refusal| laravel::abort_with(refusal.status(), refusal.to_string()))?
        .iter()
        .map(|rule| rule.id)
        .collect();
    let artifact_id = known.id.to_string();
    let stale: Vec<(i64, i64, u64)> = known
        .stale
        .iter()
        .filter(|approval| mine.contains(&approval.approval_rule_id))
        .map(|approval| {
            (
                approval.id.cast_signed(),
                approval.approver_id.cast_signed(),
                approval.approval_rule_id,
            )
        })
        .collect();
    laravel::db::transaction(async |_tx| {
        for (id, approver, _) in &stale {
            db::query!("DELETE FROM approvals WHERE id = {id} AND approver_id = {approver}")
                .update()
                .await?;
        }
        let mut inserted = 0;
        for rule_id in &mine {
            let (artifact, rule, approver, now) = (
                artifact_id.as_str(),
                rule_id.cast_signed(),
                user_id.cast_signed(),
                laravel::now().timestamp(),
            );
            inserted += db::query!(
                "INSERT INTO approvals (artifact, approval_rule_id, approver_id, created_at, updated_at)
                 VALUES ({artifact}, {rule}, {approver}, {now}, {now})
                 ON CONFLICT (artifact, approval_rule_id) DO NOTHING"
            )
            .update()
            .await?;
        }
        if inserted == 0 {
            return Err(laravel::abort_with(409, "someone else approved meanwhile; reload"));
        }
        Ok(())
    })
    .await?;
    status(user_id, artifact).await
}

/// Whether artifact `artifact` in `space` is approved: at least one rule
/// applies and each has an approval of someone who did not write it. No
/// viewer is involved: the caller decided already who sees the artifact.
///
/// # Errors
///
/// A database error.
pub async fn is_approved(artifact: &str, space: Option<u64>) -> laravel::Result<bool> {
    let Ok(id) = artifact.trim().parse::<RefId>() else {
        return Ok(false);
    };
    let (_, applicable) = applicable(&id, space).await?;
    if applicable.is_empty() {
        return Ok(false);
    }
    let writers = writers_of(&id).await?;
    let (counting, _) = approvals_of(&id.to_string(), &applicable, &writers).await?;
    let given: BTreeSet<u64> = counting.iter().map(|approval| approval.approval_rule_id).collect();
    let rules: Vec<&Rule> = applicable.iter().collect();
    Ok(rules::approved(&rules, &given))
}
