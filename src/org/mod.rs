//! Organisation units and institutes (#7, STR-02, ORG-01, GRD-10, GRD-11).
//!
//! The rules live in the framework-free core (`ulb_core::org`); this module
//! stores the rows, loads them into an [`OrgTree`] and offers them as
//! registry commands (REST under `/api/org` and MCP tools, #119).
//! Decisions: `okf/architecture/organisation.md`.

mod commands;
mod console;
mod demo;
mod handlers;
mod models;
pub mod permissions;
mod seed;

use std::collections::{BTreeMap, BTreeSet};

use laravel::db;
use ulb_core::org::{Kind, OrgError, OrgTree, Share, Unit, UnitId};

pub use console::{join, unit_by_ref};
pub use models::{OrgUnit, OrgUnitKind, OrgUnitMember, OrgUnitShare};
pub use seed::organisation;

/// Units hidden from `user_id` by a flag "möglicherweise V4" (#116): every
/// flagged unit the user may not see and every unit below it, because a
/// unit's place in the chart is part of what the flag hides.
///
/// # Errors
///
/// A database error.
pub async fn hidden_by_flag(user_id: u64) -> laravel::Result<BTreeSet<u64>> {
    let units = OrgUnit::all().await?;
    let ids: Vec<u64> = units.iter().map(|unit| unit.id).collect();
    let flagged = crate::v4_flags::hidden(user_id, "ORG", &ids).await?;
    if flagged.is_empty() {
        return Ok(flagged);
    }
    let parents: BTreeMap<u64, Option<u64>> = units.iter().map(|unit| (unit.id, unit.parent_id)).collect();
    Ok(ids
        .into_iter()
        .filter(|id| {
            // At most one step per unit, so a damaged row cannot loop.
            let mut current = Some(*id);
            for _ in 0..=parents.len() {
                let Some(unit) = current else { return false };
                if flagged.contains(&unit) {
                    return true;
                }
                current = parents.get(&unit).copied().flatten();
            }
            false
        })
        .collect())
}

/// What a user sees of the organisation: the units their membership
/// reaches (`OrgTree::can_see`) minus those hidden by a flag (#116, #600).
/// One place for "hidden means hidden": a hidden unit answers exactly like
/// an id that does not exist.
pub struct Sight {
    pub tree: OrgTree,
    pub units: Vec<UnitId>,
    pub hidden: BTreeSet<u64>,
}

impl Sight {
    /// Whether the user sees the unit's data (membership, releases) and the
    /// unit is not hidden.
    #[must_use]
    pub fn can_see(&self, unit: UnitId) -> bool {
        self.tree.can_see(&self.units, unit) && !self.hidden.contains(&unit)
    }

    /// Whether a flag hides the unit from the user.
    #[must_use]
    pub fn is_hidden(&self, unit: UnitId) -> bool {
        self.hidden.contains(&unit)
    }
}

/// The [`Sight`] of `user_id`.
///
/// # Errors
///
/// A database error.
pub async fn sight(user_id: u64) -> laravel::Result<Sight> {
    Ok(Sight {
        tree: load_tree().await?,
        units: units_of(user_id).await?,
        hidden: hidden_by_flag(user_id).await?,
    })
}

/// The unit `id` unless it is hidden from `user_id`; `404` alike for a
/// hidden and an unknown unit (#600).
///
/// # Errors
///
/// `404`, or a database error.
pub async fn require_unit(user_id: u64, id: u64) -> laravel::Result<OrgUnit> {
    if hidden_by_flag(user_id).await?.contains(&id) {
        return Err(unknown_unit());
    }
    OrgUnit::find(id).await?.ok_or_else(unknown_unit)
}

/// The answer for a unit that does not exist or is hidden.
pub fn unknown_unit() -> laravel::Error {
    laravel::abort_with(404, "no organisation unit with this id")
}

/// The input of `call` as `T` after its rules, with every unit id in
/// `fields` that is hidden from the caller swapped for an id no unit has
/// first: a hidden unit fails an `exists` rule exactly like an unknown id,
/// before any rights check (#600).
///
/// # Errors
///
/// `422` with the field errors, or a database error.
pub async fn valid_as_seen<T>(call: &crate::registry::Call, fields: &[&str]) -> laravel::Result<T>
where
    T: laravel::validation::Validate + serde::de::DeserializeOwned,
{
    let hidden = hidden_by_flag(call.user.id).await?;
    let mut input = call.input.clone();
    for field in fields {
        if let Some(value) = input.get_mut(*field)
            && hidden_id(value).is_some_and(|id| hidden.contains(&id))
        {
            *value = serde_json::json!(0);
        }
    }
    T::declared_rules().validate(&input).await?;
    call.input()
}

/// The unit id a JSON value stands for: a number, or a string that holds one
/// (the input is coerced the same way, so a hidden id as text is still it).
fn hidden_id(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

/// Loads every kind, unit and share into a validated tree. The tables hold
/// a few hundred rows even for a large organisation.
///
/// # Errors
///
/// A database error, or a server error if the stored rows do not form a
/// tree (the write paths prevent that).
pub async fn load_tree() -> laravel::Result<OrgTree> {
    let kinds = OrgUnitKind::all().await?;
    let key_of = |kind_id: u64| {
        kinds
            .iter()
            .find(|kind| kind.id == kind_id)
            .map(|kind| kind.key.clone())
            .unwrap_or_default()
    };
    let units = OrgUnit::all()
        .await?
        .into_iter()
        .map(|unit| Unit {
            id: unit.id,
            parent: unit.parent_id,
            kind: key_of(unit.kind_id),
        })
        .collect();
    let shares = OrgUnitShare::all()
        .await?
        .into_iter()
        .map(|share| Share {
            from: share.from_unit_id,
            to: share.to_unit_id,
        })
        .collect();
    let kinds = kinds
        .into_iter()
        .map(|kind| Kind {
            key: kind.key,
            label: kind.label,
            isolated: kind.isolated,
            owns_services: kind.owns_services,
        })
        .collect();
    OrgTree::new(kinds, units, shares)
        .map_err(|error| laravel::abort_with(500, format!("organisation data is inconsistent: {error}")))
}

/// The units a user belongs to; they decide what the user sees.
///
/// # Errors
///
/// A database error.
pub async fn units_of(user_id: u64) -> laravel::Result<Vec<UnitId>> {
    OrgUnitMember::query()
        .filter(OrgUnitMember::user_id.eq(user_id))
        .order_by(OrgUnitMember::org_unit_id)
        .pluck(OrgUnitMember::org_unit_id)
        .await
}

tokio::task_local! {
    /// Set while a command runs for readers who may not see persons.
    static NO_PERSONS: ();
}

/// Runs `work` as for a reader who sees no person at all (RCH-02): what it
/// answers is read by people beside the caller, such as everyone in a
/// space reading the agent's answer (#1073). [`persons_seen_by`] and
/// [`sees_persons_in`] decide every person view, so both answer "nobody".
pub async fn without_persons<F: std::future::Future>(work: F) -> F::Output {
    NO_PERSONS.scope((), work).await
}

/// Whether the current command runs inside [`without_persons`].
fn persons_hidden() -> bool {
    NO_PERSONS.try_with(|()| ()).is_ok()
}

/// The account a view may name as "the viewer's own" (a view keeps the
/// viewer's own name where it hides the others): `viewer_id`, and nobody
/// (`0`, no account) inside [`without_persons`], where others read the
/// answer too.
#[must_use]
pub fn own_person(viewer_id: u64) -> u64 {
    if persons_hidden() { 0 } else { viewer_id }
}

/// RCH-02: the accounts among `persons` that `viewer_id` may see as
/// persons: the viewer themself, and everyone the viewer sees through one
/// of that person's units (`Actor::sees_person`). For views that name
/// persons beside other data, such as the actors of an artifact's history.
///
/// # Errors
///
/// A database error.
pub async fn persons_seen_by(viewer_id: u64, persons: &BTreeSet<u64>) -> laravel::Result<BTreeSet<u64>> {
    if persons_hidden() {
        return Ok(BTreeSet::new());
    }
    let mut seen: BTreeSet<u64> = persons.iter().copied().filter(|id| *id == viewer_id).collect();
    let others: Vec<u64> = persons.iter().copied().filter(|id| *id != viewer_id).collect();
    if others.is_empty() {
        return Ok(seen);
    }
    let tree = load_tree().await?;
    let viewer = crate::roles::actor(viewer_id).await?;
    let mut units: BTreeMap<u64, Vec<UnitId>> = others.iter().map(|id| (*id, Vec::new())).collect();
    for membership in OrgUnitMember::query()
        .filter(OrgUnitMember::user_id.is_in(others))
        .get()
        .await?
    {
        units
            .entry(membership.user_id)
            .or_default()
            .push(membership.org_unit_id);
    }
    seen.extend(
        units
            .into_iter()
            .filter(|(_, person_units)| viewer.sees_person(&tree, person_units))
            .map(|(id, _)| id),
    );
    Ok(seen)
}

/// RCH-02 (#207): whether `viewer_id` sees the persons of `unit`; for
/// `None`, whether they see persons without a unit (holders of
/// `org.people.view` at the root). For persons known only by a name, such
/// as an external actor of an artifact owned by `unit`.
///
/// # Errors
///
/// A database error.
pub async fn sees_persons_in(viewer_id: u64, unit: Option<UnitId>) -> laravel::Result<bool> {
    if persons_hidden() {
        return Ok(false);
    }
    let tree = load_tree().await?;
    let viewer = crate::roles::actor(viewer_id).await?;
    Ok(viewer.sees_person(&tree, unit.as_slice()))
}

/// Advisory lock key shared by every write to the organisation tables.
const ORG_WRITE_LOCK: i64 = 7;

/// Runs a change under one transaction-level lock, so two concurrent writes
/// can never build a cycle or a duplicate that each check alone would miss.
pub async fn locked<T: Send>(change: impl AsyncFnOnce() -> laravel::Result<T> + Send) -> laravel::Result<T> {
    let key = ORG_WRITE_LOCK;
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        change().await
    })
    .await
}

/// Loads the tree and refuses (`403`) unless the user holds `key` on
/// `unit` through a role (#9, `okf/architecture/roles.md`). The chart is
/// visible to everyone signed in, so a missing right is `403`, not `404`.
async fn require_key(user_id: u64, key: &str, unit: UnitId) -> laravel::Result<OrgTree> {
    let tree = load_tree().await?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, key, unit)
        .map_err(|error| crate::roles::refused(&error))?;
    Ok(tree)
}

fn rejected(error: &OrgError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}
