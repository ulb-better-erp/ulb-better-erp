//! The organisation's actions; `commands.rs` offers them over REST under
//! `/api/org` and as MCP tools (#119). Every check runs on the server against
//! the tree loaded inside the request (`okf/architecture/organisation.md`):
//! reading the chart needs a sign-in, reading members and releases follows
//! `OrgTree::can_see`, persons need membership or `org.people.view`
//! (RCH-02), every change needs the matching key of a role (#9,
//! `super::permissions`) and runs under the organisation write lock.

use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde::Serialize;

use super::permissions::{KINDS_MANAGE, MEMBERS_MANAGE, SHARES_MANAGE, UNITS_ISOLATE, UNITS_MANAGE};
use super::{OrgUnit, OrgUnitKind, OrgUnitMember, OrgUnitShare, load_tree, locked, rejected, require_key};
use crate::models::User;

#[laravel::input(fills = OrgUnitKind)]
#[validate(authenticated)]
pub struct NewKind {
    #[validate(required, regex(r"\A[a-z0-9-]{4,32}\z"), unique(OrgUnitKind::key))]
    pub key: String,
    #[validate(required, max_length(255))]
    pub label: String,
    pub isolated: bool,
    pub owns_services: bool,
}

pub async fn kinds_index() -> laravel::Result<Vec<OrgUnitKind>> {
    OrgUnitKind::query().order_by(OrgUnitKind::id).get().await
}

/// Levels change how visibility works, so only roles of the root with
/// `org.kinds.manage` (a root-only key) add them.
pub async fn kinds_store(user: User, input: NewKind) -> laravel::Result<OrgUnitKind> {
    locked(async || {
        let root = load_tree().await?.root().or_abort(403)?;
        require_key(user.id, KINDS_MANAGE, root).await?;
        create!(OrgUnitKind { ..input }).await
    })
    .await
}

#[laravel::input(fills = OrgUnit)]
#[validate(authenticated)]
pub struct NewUnit {
    #[validate(required, exists(OrgUnit::id))]
    pub parent_id: u64,
    #[validate(required, exists(OrgUnitKind::id))]
    pub kind_id: u64,
    #[validate(required, max_length(255))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditUnit {
    #[validate(required, max_length(255))]
    pub name: Sometimes<String>,
    #[validate(required, exists(OrgUnit::id))]
    pub parent_id: Sometimes<u64>,
}

/// The organisation chart (names, levels, hierarchy) is intranet
/// information: every signed-in user reads all of it [D].
pub async fn units_index() -> laravel::Result<Vec<OrgUnit>> {
    OrgUnit::query().order_by(OrgUnit::id).get().await
}

/// Creates a unit below a parent the user manages. A unit of an isolated
/// level (an institute) hides its data from its peers and needs
/// `org.units.isolate` too. The API never creates a root: the organisation
/// itself comes from the seeder or the console.
pub async fn units_store(user: User, input: NewUnit) -> laravel::Result<OrgUnit> {
    locked(async || {
        require_key(user.id, UNITS_MANAGE, input.parent_id).await?;
        if is_isolated(input.kind_id).await? {
            require_key(user.id, UNITS_ISOLATE, input.parent_id).await?;
        }
        create!(OrgUnit { ..input }).await
    })
    .await
}

/// Renames or moves a unit. A move needs the right on the unit and on the
/// new parent, and must keep the tree a tree.
pub async fn units_update(user: User, mut org_unit: OrgUnit, input: EditUnit) -> laravel::Result<OrgUnit> {
    locked(async || {
        let tree = require_key(user.id, UNITS_MANAGE, org_unit.id).await?;
        if let Sometimes::Present(parent_id) = input.parent_id {
            require_key(user.id, UNITS_MANAGE, parent_id).await?;
            if is_isolated(org_unit.kind_id).await? {
                require_key(user.id, UNITS_ISOLATE, parent_id).await?;
            }
            tree.check_move(org_unit.id, parent_id)
                .map_err(|error| rejected(&error))?;
            update!(org_unit { parent_id: parent_id }).await?;
        }
        if let Sometimes::Present(name) = &input.name {
            update!(org_unit { name: name }).await?;
        }
        Ok(())
    })
    .await?;
    Ok(org_unit)
}

/// Deletes a unit without sub-units, members or releases; never the root.
pub async fn units_destroy(user: User, org_unit: OrgUnit) -> laravel::Result<()> {
    locked(async || {
        require_key(user.id, UNITS_MANAGE, org_unit.id).await?;
        if org_unit.parent_id.is_none() {
            laravel::abort!(422, "the root unit cannot be deleted");
        }
        let id = org_unit.id;
        let children = OrgUnit::query().filter(OrgUnit::parent_id.eq(id)).count().await?;
        let members = OrgUnitMember::query()
            .filter(OrgUnitMember::org_unit_id.eq(id))
            .count()
            .await?;
        let shares = OrgUnitShare::query()
            .filter(OrgUnitShare::from_unit_id.eq(id) | OrgUnitShare::to_unit_id.eq(id))
            .count()
            .await?;
        let spaces = crate::spaces::Space::query()
            .filter(crate::spaces::Space::team_id.eq(id))
            .count()
            .await?;
        if children + members + shares + spaces > 0 {
            laravel::abort!(409, "the unit still has sub-units, members, releases or a space");
        }
        org_unit.delete().await
    })
    .await
}

async fn is_isolated(kind_id: u64) -> laravel::Result<bool> {
    Ok(OrgUnitKind::query()
        .find(kind_id)
        .await?
        .is_some_and(|kind| kind.isolated))
}

#[derive(Debug, Serialize)]
pub struct MemberView {
    pub id: u64,
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewMember {
    #[validate(required, exists(User::id))]
    pub user_id: u64,
}

/// Who works in a unit is data of that unit: visible to its own members,
/// to units it was released to, and to holders of `org.people.view` for
/// it; hidden (`404`) for everyone else. So another institute does not learn who works there, and the
/// level above (a division) sees no persons of the teams below (RCH-02).
pub async fn members_index(user: User, org_unit: OrgUnit) -> laravel::Result<Vec<MemberView>> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user.id).await?;
    laravel::abort_unless(actor.sees_persons_of(&tree, org_unit.id), 404)?;
    let memberships = OrgUnitMember::query()
        .filter(OrgUnitMember::org_unit_id.eq(org_unit.id))
        .get()
        .await?;
    if memberships.is_empty() {
        return Ok(Vec::new());
    }
    let users = User::query()
        .filter(User::id.is_in(memberships.iter().map(|m| m.user_id).collect::<Vec<_>>()))
        .order_by(User::id)
        .get()
        .await?;
    Ok(users
        .into_iter()
        .map(|member| MemberView {
            id: member.id,
            name: member.name,
        })
        .collect())
}

/// Adds a member: needs `org.members.manage`. Membership gives sight of the
/// unit's data, never rights; rights come only from roles.
pub async fn members_store(user: User, org_unit: OrgUnit, input: NewMember) -> laravel::Result<OrgUnitMember> {
    locked(async || {
        require_key(user.id, MEMBERS_MANAGE, org_unit.id).await?;
        let existing = OrgUnitMember::query()
            .filter(OrgUnitMember::org_unit_id.eq(org_unit.id) & OrgUnitMember::user_id.eq(input.user_id))
            .count()
            .await?;
        laravel::abort_if(existing > 0, 409)?;
        create!(OrgUnitMember {
            org_unit_id: org_unit.id,
            user_id: input.user_id
        })
        .await
    })
    .await
}

/// Removes a member: needs `org.members.manage`; refused (`409`) when it
/// would remove the last administrator (rights need membership, #9).
pub async fn members_destroy(viewer: User, org_unit: OrgUnit, user: User) -> laravel::Result<()> {
    crate::roles::keeping_administrator(async |_tree| {
        require_key(viewer.id, MEMBERS_MANAGE, org_unit.id).await?;
        let deleted = OrgUnitMember::query()
            .filter(OrgUnitMember::org_unit_id.eq(org_unit.id) & OrgUnitMember::user_id.eq(user.id))
            .delete()
            .await?;
        laravel::abort_if(deleted == 0, 404)
    })
    .await
}

#[laravel::input(fills = OrgUnitShare)]
#[validate(authenticated)]
pub struct NewShare {
    #[validate(required, exists(OrgUnit::id))]
    pub from_unit_id: u64,
    #[validate(required, exists(OrgUnit::id))]
    pub to_unit_id: u64,
}

/// Every release whose released data the user can see: the ones their
/// units gave, the ones given to them, and those of units below them.
pub async fn shares_index(user: User) -> laravel::Result<Vec<OrgUnitShare>> {
    let sight = super::sight(user.id).await?;
    let shares = OrgUnitShare::query().order_by(OrgUnitShare::id).get().await?;
    Ok(shares
        .into_iter()
        .filter(|share| sight.can_see(share.from_unit_id) && !sight.is_hidden(share.to_unit_id))
        .collect())
}

/// Only a holder of `org.shares.manage` for the data releases it (sharing between institutes only
/// by explicit release, Q12); central managers manage institutes too.
pub async fn shares_store(user: User, input: NewShare) -> laravel::Result<OrgUnitShare> {
    locked(async || {
        require_key(user.id, SHARES_MANAGE, input.from_unit_id).await?;
        let existing = OrgUnitShare::query()
            .filter(OrgUnitShare::from_unit_id.eq(input.from_unit_id) & OrgUnitShare::to_unit_id.eq(input.to_unit_id))
            .count()
            .await?;
        laravel::abort_if(existing > 0, 409)?;
        create!(OrgUnitShare { ..input }).await
    })
    .await
}

pub async fn shares_destroy(user: User, org_unit_share: OrgUnitShare) -> laravel::Result<()> {
    locked(async || {
        require_key(user.id, SHARES_MANAGE, org_unit_share.from_unit_id).await?;
        org_unit_share.delete().await
    })
    .await
}
