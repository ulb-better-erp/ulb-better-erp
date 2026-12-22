//! Approval rules: list, add, remove (ANF-04, ANF-05). A rule binds a role
//! to an artifact type, a space or both; adding and removing one needs
//! [`MANAGE`] where the rule takes effect.

use laravel::db;
use serde::Serialize;
use ulb_bundle_approvals::{MAX_RULES, Part, check_rule};
use ulb_core::org::{OrgTree, UnitId};

use super::{ApprovalRule, MANAGE, approvable};
use crate::org::load_tree;
use crate::roles::Role;
use crate::spaces::Space;

/// A role as a rule names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoleRef {
    pub id: u64,
    pub name: String,
}

/// A space as a rule names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceRef {
    pub id: u64,
    pub name: String,
}

/// An approval rule as the viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleView {
    pub id: u64,
    pub role: RoleRef,
    /// The artifact type prefix, `None` for every type.
    pub artifact_type: Option<String>,
    /// `None` for every space.
    pub space: Option<SpaceRef>,
    /// `do`, `approve`, `consult` or `inform`.
    pub part: &'static str,
}

/// The unit where a rule takes effect: the space's team, or the root for a
/// rule of every space.
pub(super) fn place(tree: &OrgTree, space: Option<&Space>) -> laravel::Result<UnitId> {
    match space {
        Some(space) => Ok(space.team_id),
        None => tree
            .root()
            .ok_or_else(|| laravel::abort_with(500, "the organisation has no root")),
    }
}

/// `403` unless `user_id` holds [`MANAGE`] on `unit`.
async fn require_manage(user_id: u64, tree: &OrgTree, unit: UnitId) -> laravel::Result<()> {
    crate::roles::require(user_id, tree, MANAGE, unit).await.map(|_| ())
}

/// The role `role_id` if its owner is visible to `user_id`, else `404`
/// alike for a missing and a hidden role: a role of a unit hidden by a flag
/// "möglicherweise V4" is hidden with it (#600).
async fn visible_role(user_id: u64, role_id: u64) -> laravel::Result<Role> {
    let sight = crate::org::sight(user_id).await?;
    Role::find(role_id)
        .await?
        .filter(|role| sight.can_see(role.org_unit_id))
        .ok_or_else(|| laravel::abort_with(404, "no such role"))
}

/// The part of a stored rule; the database allows only the four keys.
pub(super) fn part_of(rule: &ApprovalRule) -> Part {
    Part::parse(&rule.part).unwrap_or(Part::Approve)
}

fn view(rule: &ApprovalRule, roles: &[Role], spaces: &[Space]) -> Option<RuleView> {
    let role = roles.iter().find(|role| role.id == rule.role_id)?;
    let space = match rule.space_id {
        Some(space_id) => Some(spaces.iter().find(|space| space.id == space_id)?),
        None => None,
    };
    Some(RuleView {
        id: rule.id,
        role: RoleRef {
            id: role.id,
            name: role.name.clone(),
        },
        artifact_type: rule.artifact_type.clone(),
        space: space.map(|space| SpaceRef {
            id: space.id,
            name: space.name.clone(),
        }),
        part: part_of(rule).key(),
    })
}

/// The rules `user_id` sees: those whose role's owner they see and whose
/// space, if any, they see; in the order they were added.
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<RuleView>> {
    let sight = crate::org::sight(user_id).await?;
    let rules = ApprovalRule::query().order_by(ApprovalRule::id).get().await?;
    let role_ids: Vec<u64> = rules.iter().map(|rule| rule.role_id).collect();
    let roles: Vec<Role> = Role::query()
        .filter(Role::id.is_in(role_ids))
        .get()
        .await?
        .into_iter()
        .filter(|role| sight.can_see(role.org_unit_id))
        .collect();
    let spaces = crate::spaces::visible_spaces(user_id).await?;
    Ok(rules.iter().filter_map(|rule| view(rule, &roles, &spaces)).collect())
}

/// `user_id` adds a rule: holders of `role_id` play `part` (approve unless
/// given) for documents of `artifact_type` and/or in `space_id`. One statement inserts it, so two
/// managers adding the same rule get one rule and one `409`.
///
/// # Errors
///
/// `404` for a role or space the caller does not see; `403` without
/// [`MANAGE`] where the rule takes effect; `422` for a role that does not
/// take effect everywhere the rule applies, a rule without a target, a
/// type that cannot be approved, or too many rules; `409` for a rule that
/// exists.
pub async fn create(
    user_id: u64,
    role_id: u64,
    artifact_type: Option<&str>,
    space_id: Option<u64>,
    part: Part,
) -> laravel::Result<RuleView> {
    let artifact_type = artifact_type.map(str::trim).filter(|kind| !kind.is_empty());
    let tree = load_tree().await?;
    let space = match space_id {
        Some(space_id) => Some(crate::spaces::require_visible(user_id, space_id).await?),
        None => None,
    };
    let role = visible_role(user_id, role_id).await?;
    let unit = place(&tree, space.as_ref())?;
    require_manage(user_id, &tree, unit).await?;
    // The role must take effect wherever the rule applies: in the space,
    // or, for a rule of every space, everywhere (a role of the root). Else
    // documents outside the role's part could never be approved.
    if !tree.is_within(unit, role.org_unit_id) {
        return Err(laravel::abort_with(
            422,
            "the role belongs to a part of the organisation and takes no effect everywhere the rule applies",
        ));
    }
    let existing = usize::try_from(ApprovalRule::query().count().await?).unwrap_or(MAX_RULES);
    check_rule(artifact_type, space_id, &approvable(), existing)
        .map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let (role, kind, space_ref, creator, now, max, part_key) = (
        role.id.cast_signed(),
        artifact_type,
        space_id.map(u64::cast_signed),
        user_id.cast_signed(),
        laravel::now().timestamp(),
        i64::try_from(MAX_RULES).unwrap_or(i64::MAX),
        part.key(),
    );
    // One statement: the limit holds also when two managers add at once.
    let inserted = db::query!(
        "INSERT INTO approval_rules (role_id, artifact_type, space_id, part, created_by, created_at, updated_at)
         SELECT {role}, {kind}, {space_ref}, {part_key}, {creator}, {now}, {now}
         WHERE (SELECT count(*) FROM approval_rules) < {max} ON CONFLICT DO NOTHING"
    )
    .update()
    .await?;
    if inserted == 0 {
        let full = usize::try_from(ApprovalRule::query().count().await?).unwrap_or(MAX_RULES) >= MAX_RULES;
        return Err(if full {
            laravel::abort_with(422, ulb_bundle_approvals::RuleError::TooMany.to_string())
        } else {
            laravel::abort_with(409, "this approval rule exists already")
        });
    }
    let rule = ApprovalRule::query()
        .filter(ApprovalRule::role_id.eq(role_id))
        .order_by(ApprovalRule::id.desc())
        .get()
        .await?
        .into_iter()
        .find(|rule| (rule.artifact_type.as_deref(), rule.space_id) == (artifact_type, space_id))
        .ok_or_else(|| laravel::abort_with(500, "the rule vanished"))?;
    let roles = vec![visible_role(user_id, role_id).await?];
    let spaces: Vec<Space> = space.into_iter().collect();
    view(&rule, &roles, &spaces).ok_or_else(|| laravel::abort_with(500, "the rule cannot be shown"))
}

/// `user_id` removes rule `rule_id`, and with it its approvals: documents
/// it applied to no longer need it.
///
/// # Errors
///
/// `404` for a rule the caller does not see (its space or role hidden); `403`
/// without [`MANAGE`] where it takes effect; a database error.
pub async fn delete(user_id: u64, rule_id: u64) -> laravel::Result<()> {
    let unknown = || laravel::abort_with(404, "no such approval rule");
    let rule = ApprovalRule::find(rule_id).await?.ok_or_else(unknown)?;
    let tree = load_tree().await?;
    // A rule whose space or role the caller does not see (hidden with its
    // unit, #600) answers like a rule that does not exist.
    let space = match rule.space_id {
        Some(space_id) => Some(
            crate::spaces::find_visible(user_id, space_id)
                .await?
                .ok_or_else(unknown)?,
        ),
        None => None,
    };
    let sight = crate::org::sight(user_id).await?;
    Role::find(rule.role_id)
        .await?
        .filter(|role| sight.can_see(role.org_unit_id))
        .ok_or_else(unknown)?;
    let unit = place(&tree, space.as_ref())?;
    require_manage(user_id, &tree, unit).await?;
    let id = rule.id.cast_signed();
    db::query!("DELETE FROM approval_rules WHERE id = {id}")
        .update()
        .await?;
    Ok(())
}

/// The space of rule `rule_id` for the switch check: `404` for a rule
/// that does not exist or whose space the caller does not see.
///
/// # Errors
///
/// `404`; a database error.
pub async fn space_of_rule(user_id: u64, rule_id: u64) -> laravel::Result<Option<u64>> {
    let rule = ApprovalRule::find(rule_id)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "no such approval rule"))?;
    if let Some(space_id) = rule.space_id {
        crate::spaces::require_visible(user_id, space_id).await?;
    }
    Ok(rule.space_id)
}

// Holding the role of a rule lets a person approve (#993): whoever gives
// that role stands above the rule, on the space's team for a rule of a
// space, on the root for a rule of every space.
inventory::submit! {
    crate::roles::PowerByRole {
        table: "approval_rules",
        anchors: |role_id| Box::pin(async move {
            let rules = ApprovalRule::query().filter(ApprovalRule::role_id.eq(role_id)).get().await?;
            let ids: Vec<u64> = rules.iter().filter_map(|rule| rule.space_id).collect();
            let spaces = if ids.is_empty() {
                Vec::new()
            } else {
                Space::query().filter(Space::id.is_in(ids)).get().await?
            };
            // A rule of every space is the root's (`None`); a rule whose
            // space is gone has no place left.
            Ok(rules
                .iter()
                .filter_map(|rule| match rule.space_id {
                    Some(id) => spaces.iter().find(|space| space.id == id).map(|space| Some(space.team_id)),
                    None => Some(None),
                })
                .collect())
        }),
    }
}
