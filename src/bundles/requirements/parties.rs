//! The parties of a requirement (#76; STK-02, STK-05): accounts a writer
//! names as its stakeholders or its product owner. The rules are
//! `ulb_bundle_requirements::parties`.
//!
//! * **Read as a party:** a named account reads the requirement like its
//!   submitter (#74): sections, versions, stages and feedback, never the
//!   team's work items; the stakeholder portal lists it.
//! * **Name:** [`super::WRITE`] on the space's team. A writer names only
//!   persons they see (RCH-02) or who submitted a requirement to the
//!   space; anyone else is refused like an unknown account. Naming replaces the list.
//! * **See the parties:** whoever sees the space, each party only if the
//!   viewer sees that person (RCH-02) or it submitted to the space; a
//!   party sees none, since the portal shows them their own role. Naming
//!   keeps the parties the writer does not see.
//! * **Doors:** the commands are the bundle `stakeholder-portal`'s.

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use ulb_bundle_requirements::parties::{self as rules, Role};
use ulb_core::{Classified, InformationClass};

use super::{Requirement, RequirementParty, RequirementSubmission, refused, require_write, visible};
use crate::models::User;
use crate::org::{OrgUnitMember, persons_seen_by};

/// A party names a requirement and an account: intranet data like a
/// requirement's authors [D].
impl Classified for RequirementParty {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Whether `user_id` is a named party of requirement `id`.
///
/// # Errors
///
/// A database error.
pub async fn is_party(user_id: u64, id: u64) -> laravel::Result<bool> {
    Ok(RequirementParty::query()
        .filter(RequirementParty::requirement_id.eq(id) & RequirementParty::user_id.eq(user_id))
        .first()
        .await?
        .is_some())
}

/// The requirements `user_id` is a named party of.
///
/// # Errors
///
/// A database error.
pub async fn named(user_id: u64) -> laravel::Result<BTreeSet<u64>> {
    Ok(RequirementParty::query()
        .filter(RequirementParty::user_id.eq(user_id))
        .pluck(RequirementParty::requirement_id)
        .await?
        .into_iter()
        .collect())
}

/// The roles `user_id` holds in requirement `id`, in order.
///
/// # Errors
///
/// A database error.
pub async fn roles_of(user_id: u64, id: u64) -> laravel::Result<Vec<Role>> {
    let mut roles: Vec<Role> = RequirementParty::query()
        .filter(RequirementParty::requirement_id.eq(id) & RequirementParty::user_id.eq(user_id))
        .get()
        .await?
        .iter()
        .filter_map(|row| Role::parse(&row.role))
        .collect();
    roles.sort();
    Ok(roles)
}

/// One party as the team sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartyView {
    pub user_id: u64,
    pub name: String,
    /// `stakeholder` or `product_owner`.
    pub role: &'static str,
}

/// A person a writer may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: u64,
    pub name: String,
}

/// The parties of a requirement and, for a writer, whom they may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Parties {
    pub parties: Vec<PartyView>,
    pub may_write: bool,
    /// Empty unless `may_write`.
    pub choices: Vec<Choice>,
}

/// The persons `user_id` may name on a requirement of `space_id`: the
/// persons they see and whoever submitted a requirement to that space,
/// the outside people the team already deals with.
async fn nameable(user_id: u64, space_id: u64) -> laravel::Result<BTreeSet<u64>> {
    let members: BTreeSet<u64> = OrgUnitMember::query()
        .pluck(OrgUnitMember::user_id)
        .await?
        .into_iter()
        .collect();
    let mut found = persons_seen_by(user_id, &members).await?;
    let of_space: Vec<u64> = Requirement::query()
        .filter(Requirement::space_id.eq(space_id))
        .pluck(Requirement::id)
        .await?;
    found.extend(
        RequirementSubmission::query()
            .filter(RequirementSubmission::requirement_id.is_in(of_space))
            .pluck(RequirementSubmission::submitted_by)
            .await?,
    );
    Ok(found)
}

/// The parties of requirement `id` for who sees its space.
///
/// # Errors
///
/// `404` for a hidden requirement; a database error.
pub async fn list(user_id: u64, id: u64) -> laravel::Result<Parties> {
    let (_, space) = visible(user_id, id).await?;
    let may_write = super::may_write(user_id, &space).await?;
    let nameable = nameable(user_id, space.id).await?;
    let mut parties = Vec::new();
    for row in RequirementParty::query()
        .filter(RequirementParty::requirement_id.eq(id))
        .order_by(RequirementParty::id)
        .get()
        .await?
    {
        // RCH-02: a person the viewer does not see stays unnamed and out.
        if !nameable.contains(&row.user_id) {
            continue;
        }
        let (Some(role), Some(user)) = (Role::parse(&row.role), User::find(row.user_id).await?) else {
            continue;
        };
        parties.push(PartyView {
            user_id: user.id,
            name: user.name,
            role: role.as_str(),
        });
    }
    let mut choices = Vec::new();
    if may_write {
        for person in nameable {
            if let Some(user) = User::find(person).await? {
                choices.push(Choice {
                    id: user.id,
                    name: user.name,
                });
            }
        }
        choices.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    }
    Ok(Parties {
        parties,
        may_write,
        choices,
    })
}

/// Names the stakeholders and the product owner of requirement `id`,
/// replacing the ones named before.
///
/// # Errors
///
/// `404` for a hidden requirement, `403` without `requirements.write`,
/// `422` for too many stakeholders, one named twice or an account the
/// writer may not name; a database error.
pub async fn update(
    user_id: u64,
    id: u64,
    stakeholders: &[u64],
    product_owner: Option<u64>,
) -> laravel::Result<Parties> {
    let (_, space) = visible(user_id, id).await?;
    require_write(user_id, &space).await?;
    let nameable = nameable(user_id, space.id).await?;
    let parties = rules::check(stakeholders, product_owner, |person| nameable.contains(&person))
        .map_err(|problems| refused(&problems))?;
    let mut rows: Vec<(u64, &'static str)> = parties
        .into_iter()
        .map(|(person, role)| (person, role.as_str()))
        .collect();
    // Parties the writer does not see stay as they are: the writer could
    // neither see nor name them again (RCH-02). A new product owner
    // replaces a hidden one.
    let owner_named = product_owner.is_some();
    rows.extend(
        RequirementParty::query()
            .filter(RequirementParty::requirement_id.eq(id))
            .get()
            .await?
            .into_iter()
            .filter(|row| !nameable.contains(&row.user_id))
            .filter_map(|row| Role::parse(&row.role).map(|role| (row.user_id, role)))
            .filter(|(_, role)| !(owner_named && *role == Role::ProductOwner))
            .map(|(person, role)| (person, role.as_str())),
    );
    db::transaction(async |_tx| {
        // One naming at a time per requirement: a parallel one waits and
        // then replaces this one whole, never mixes with it.
        db::query!("SELECT id FROM requirements WHERE id = {id} FOR UPDATE")
            .statement()
            .await?;
        db::query!("DELETE FROM requirement_parties WHERE requirement_id = {id}")
            .statement()
            .await?;
        let now = laravel::now().timestamp();
        for &(person, role) in &rows {
            db::query!(
                "INSERT INTO requirement_parties (requirement_id, user_id, role, named_by, created_at, updated_at)
                 VALUES ({id}, {person}, {role}, {user_id}, {now}, {now})"
            )
            .statement()
            .await?;
        }
        Ok(())
    })
    .await?;
    list(user_id, id).await
}

/// The user stories of a service draft's project (SLC-09.8): the
/// requirements of the space that everyone who sees it reads, so none
/// that is flagged "möglicherweise V4" or classed V3.
async fn user_stories(space_id: u64) -> laravel::Result<crate::registry::tallies::Tally> {
    let space_id = space_id.cast_signed();
    let count: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM requirements r WHERE r.space_id = {space_id}
           AND NOT EXISTS (SELECT 1 FROM v4_flags f WHERE f.artifact_prefix = 'REQ' AND f.artifact_number = r.id)
           AND NOT EXISTS (SELECT 1 FROM artifact_classes c
                           WHERE c.artifact_prefix = 'REQ' AND c.artifact_number = r.id AND c.class = 'V3')"
    )
    .scalar()
    .await?;
    let count = count.unwrap_or(0).cast_unsigned();
    Ok(crate::registry::tallies::Tally {
        done: count,
        total: count,
    })
}

inventory::submit! {
    crate::registry::tallies::SpaceTally {
        bundle: super::KEY,
        key: "user_stories",
        tally: |space_id| Box::pin(user_stories(space_id)),
    }
}
