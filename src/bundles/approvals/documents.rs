//! Approvals of documents: which rules apply to an artifact, which have an
//! approval, who may approve now, and the workflow condition
//! `approvals.approved`. An approval counts only while its approver did
//! not write the document: who writes after approving loses the approval
//! (four-eyes rule, ANF-04).

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use std::collections::BTreeMap;

use ulb_bundle_approvals::{self as rules, CONDITION, Part, Rule};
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

/// Most holders of one role a panel names [V]; more are counted.
pub const MAX_HOLDERS: usize = 50;

/// One holder of a rule's role where the document lives, and their state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Holder {
    pub person: Person,
    /// `approved` (their approval counts), `done` (another holder's
    /// approval counts for the rule), `open` (may approve), `wrote` (wrote
    /// the document, never approves) or `involved` (a part that does not
    /// approve).
    pub state: &'static str,
}

/// One rule that applies to the document, and its approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleState {
    pub rule_id: u64,
    /// The role's name, `None` when the viewer does not see its owner.
    pub role: Option<String>,
    pub artifact_type: Option<String>,
    pub space_id: Option<u64>,
    /// `do`, `approve`, `consult` or `inform`.
    pub part: &'static str,
    /// The letter of the part in the document's method, such as `A`.
    pub letter: char,
    /// The approval that counts, if any (approving rules only).
    pub approval: Option<ApprovalView>,
    /// The holders of the role the viewer may see as persons, at most
    /// [`MAX_HOLDERS`].
    pub holders: Vec<Holder>,
    /// Holders not named: hidden from the viewer (RCH-02) or past the limit.
    pub unnamed: usize,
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
    /// `raci` or `daci`: how the parts are named (#45).
    pub method: &'static str,
    /// The rules that apply, every part, in the order of the letters, then
    /// in the order they were added.
    pub rules: Vec<RuleState>,
}

/// What is known about one document for one viewer.
struct Known {
    id: RefId,
    badge: BadgeView,
    approvable: bool,
    /// Every rule that applies, any part.
    involved: Vec<Rule>,
    /// The approving rules among them.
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
        part: super::rules::part_of(row),
    }
}

/// The rules of every part that apply to a document of `id`'s type in
/// `space`, or none when the type names no writers.
async fn involved(id: &RefId, space: Option<u64>) -> laravel::Result<(bool, Vec<Rule>)> {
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
    let applying = rules::involved(&all, id.prefix(), space).into_iter().cloned().collect();
    Ok((true, applying))
}

/// The approving rules among `involved`.
fn approving(involved: &[Rule]) -> Vec<Rule> {
    involved
        .iter()
        .filter(|rule| rule.part == Part::Approve)
        .cloned()
        .collect()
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
    let (approvable, involved) = involved(&id, badge.space).await?;
    let applicable = approving(&involved);
    let writers = writers_of(&id).await?;
    let (counting, stale) = approvals_of(&id.to_string(), &applicable, &writers).await?;
    Ok(Known {
        id,
        badge,
        approvable,
        involved,
        applicable,
        counting,
        stale,
        writers,
    })
}

/// Where a document lives for its roles: the team of its space; for a
/// document of no space the unit that owns it (`OwnedType`, such as the
/// team that looks after a service), else the root.
async fn place(tree: &ulb_core::org::OrgTree, id: &RefId, space: Option<u64>) -> laravel::Result<Option<u64>> {
    if let Some(space_id) = space {
        return Ok(crate::spaces::Space::find(space_id).await?.map(|space| space.team_id));
    }
    if let Some(owned) = crate::events::log::owners::of(id.prefix())
        && let Some(owner) = (owned.owner)(id.number()).await?
    {
        return Ok(Some(owner));
    }
    Ok(tree.root())
}

/// The roles `user_id` holds where document `id` of `space` lives ([`place`]).
async fn roles_held(user_id: u64, id: &RefId, space: Option<u64>) -> laravel::Result<BTreeSet<u64>> {
    let tree = load_tree().await?;
    let Some(target) = place(&tree, id, space).await? else {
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

/// The holders of each of `role_ids` where document `id` of `space` lives
/// ([`place`]): whoever holds the role there by the permission rule, sorted
/// by id. A fixed number of queries, however many hold the roles.
async fn holders(id: &RefId, space: Option<u64>, role_ids: &BTreeSet<u64>) -> laravel::Result<BTreeMap<u64, Vec<u64>>> {
    let mut by_role: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    if role_ids.is_empty() {
        return Ok(by_role);
    }
    let tree = load_tree().await?;
    let Some(target) = place(&tree, id, space).await? else {
        return Ok(by_role);
    };
    let wanted: Vec<u64> = role_ids.iter().copied().collect();
    let assignments = RoleAssignment::query()
        .filter(RoleAssignment::role_id.is_in(wanted.clone()))
        .get()
        .await?;
    let roles = Role::query().filter(Role::id.is_in(wanted)).get().await?;
    let users: BTreeSet<u64> = assignments.iter().map(|assignment| assignment.user_id).collect();
    let members = crate::org::OrgUnitMember::query()
        .filter(crate::org::OrgUnitMember::user_id.is_in(users.iter().copied().collect::<Vec<_>>()))
        .get()
        .await?;
    for user in users {
        let units: Vec<u64> = members
            .iter()
            .filter(|member| member.user_id == user)
            .map(|member| member.org_unit_id)
            .collect();
        let grants: Vec<rules::RoleGrant> = assignments
            .iter()
            .filter(|assignment| assignment.user_id == user)
            .filter_map(|assignment| {
                let role = roles.iter().find(|role| role.id == assignment.role_id)?;
                Some(rules::RoleGrant {
                    role_id: role.id,
                    scope: assignment.org_unit_id,
                    owner: role.org_unit_id,
                })
            })
            .collect();
        for role in rules::roles_held(&tree, &units, &grants, target) {
            by_role.entry(role).or_default().push(user);
        }
    }
    Ok(by_role)
}

/// The state of holder `user` under `rule`.
fn holder_state(rule: &Rule, user: u64, known: &Known) -> &'static str {
    if rule.part != Part::Approve {
        "involved"
    } else if known
        .counting
        .iter()
        .any(|approval| approval.approval_rule_id == rule.id && approval.approver_id == user)
    {
        "approved"
    } else if known.writers.contains(&user) {
        "wrote"
    } else if known
        .counting
        .iter()
        .any(|approval| approval.approval_rule_id == rule.id)
    {
        "done"
    } else {
        "open"
    }
}

async fn view(user_id: u64, known: Known) -> laravel::Result<StatusView> {
    let given = known.given();
    let held = roles_held(user_id, &known.id, known.badge.space).await?;
    let may_approve = rules::approve(&known.rules(), &given, &held, known.writers.contains(&user_id)).is_ok();
    let method = super::methods::method_of(known.id.prefix()).await?;
    let role_ids: BTreeSet<u64> = known.involved.iter().map(|rule| rule.role_id).collect();
    let holders = holders(&known.id, known.badge.space, &role_ids).await?;
    let mut named: BTreeSet<u64> = known.counting.iter().map(|approval| approval.approver_id).collect();
    named.extend(holders.values().flatten().copied());
    let seen = persons(user_id, &named).await?;
    let person = |id: u64| seen.iter().find(|person| person.id == id).cloned();
    let tree = load_tree().await?;
    let units = units_of(user_id).await?;
    let roles = Role::query()
        .filter(Role::id.is_in(role_ids.iter().copied().collect::<Vec<_>>()))
        .get()
        .await?;
    let mut ordered: Vec<&Rule> = known.involved.iter().collect();
    ordered.sort_by_key(|rule| (rule.part, rule.id));
    let states = ordered
        .into_iter()
        .map(|rule| {
            let all = holders.get(&rule.role_id).cloned().unwrap_or_default();
            let shown: Vec<Holder> = all
                .iter()
                .filter_map(|id| person(*id))
                .take(MAX_HOLDERS)
                .map(|person| Holder {
                    state: holder_state(rule, person.id, &known),
                    person,
                })
                .collect();
            RuleState {
                rule_id: rule.id,
                role: roles
                    .iter()
                    .find(|role| role.id == rule.role_id && tree.can_see(&units, role.org_unit_id))
                    .map(|role| role.name.clone()),
                artifact_type: rule.artifact_type.clone(),
                space_id: rule.space_id,
                part: rule.part.key(),
                letter: method.letter(rule.part),
                approval: known
                    .counting
                    .iter()
                    .find(|approval| approval.approval_rule_id == rule.id)
                    .map(|approval| ApprovalView {
                        approver: person(approval.approver_id),
                        at: approval.created_at.to_string(),
                    }),
                unnamed: all.len() - shown.len(),
                holders: shown,
            }
        })
        .collect();
    Ok(StatusView {
        approved: rules::approved(&known.rules(), &given),
        artifact: known.badge,
        approvable: known.approvable,
        may_approve,
        method: method.key(),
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
    let held = roles_held(user_id, &known.id, known.badge.space).await?;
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
    // The type's bundle acts once the document is approved (SVC-04), whichever
    // door the last approval came through.
    if let Some(hook) = super::on_approved(known.id.prefix())
        && is_approved(&artifact_id, known.badge.space).await?
    {
        (hook.run)(known.id.number()).await?;
    }
    status(user_id, artifact).await
}

/// Removes every approval of `artifact`: the document starts its next
/// decision with none (a service draft that moved to its next phase).
///
/// # Errors
///
/// A database error.
pub async fn withdraw(artifact: &str) -> laravel::Result<u64> {
    db::query!("DELETE FROM approvals WHERE artifact = {artifact}")
        .update()
        .await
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
    let (_, involved) = involved(&id, space).await?;
    let applicable = approving(&involved);
    if applicable.is_empty() {
        return Ok(false);
    }
    let writers = writers_of(&id).await?;
    let (counting, _) = approvals_of(&id.to_string(), &applicable, &writers).await?;
    let given: BTreeSet<u64> = counting.iter().map(|approval| approval.approval_rule_id).collect();
    let rules: Vec<&Rule> = applicable.iter().collect();
    Ok(rules::approved(&rules, &given))
}
