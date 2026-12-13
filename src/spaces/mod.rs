//! Spaces (Räume, #10, BRD-05, CHT-08, GRD-06): one space per team, the
//! team's services as sections, slots for board, wiki, files and chat that
//! bundles fill (`okf/architecture/spaces.md`).
//!
//! The rules live in the framework-free core (`ulb_core::space`); this
//! module stores the rows, offers them as registry commands (REST and MCP,
//! `commands.rs`), renders the space page and lists the user's spaces in
//! the left navigation. Who sees a space follows the organisation
//! (`OrgTree::can_see` on the team); who changes it is a manager of the
//! team or above, until roles (#9) replace the flag.

mod classes;
mod commands;
mod console;
mod demo;
mod models;
mod page;

use laravel::auth::Authenticate;
use laravel::db;
use laravel::prelude::*;
use serde_json::{Value, json};
use ulb_core::InformationClass;
use ulb_core::registry as switch_rules;
use ulb_core::space::{self as rules, Slot, SlotClaim, SpaceError};

pub use demo::demo_space;
pub use models::{Space, SpaceSection};

use crate::org::{OrgUnit, load_tree, units_of};

/// A bundle's claim on a slot of every space, registered with
/// `inventory::submit!` in the bundle's own file. `path` contains
/// `{space_id}` and lies under the bundle's `Views` prefix, so the bundle's
/// switch hides the page and the slot together. The test
/// `every_registered_slot_is_valid` runs [`check`] over every claim linked
/// into the application.
#[derive(Debug)]
pub struct SpaceSlot {
    /// The slot it fills.
    pub slot: Slot,
    /// The bundle key.
    pub bundle: &'static str,
    /// The page of the slot, such as `/board/spaces/{space_id}`.
    pub path: &'static str,
}

inventory::collect!(SpaceSlot);

/// Every registered slot claim, in slot order.
#[must_use]
pub fn slot_claims() -> Vec<SlotClaim> {
    let mut claims: Vec<SlotClaim> = inventory::iter::<SpaceSlot>
        .into_iter()
        .map(|claim| SlotClaim {
            slot: claim.slot,
            bundle: claim.bundle.to_owned(),
            path: claim.path.to_owned(),
        })
        .collect();
    claims.sort_by(|a, b| (a.slot, &a.bundle).cmp(&(b.slot, &b.bundle)));
    claims
}

/// Checks the slot claims against the registered bundles and views.
///
/// # Errors
///
/// Every problem, one per line.
pub fn check() -> Result<(), String> {
    let bundles: Vec<&str> = crate::registry::bundles().iter().map(|bundle| bundle.key).collect();
    let views: Vec<(&str, &str)> = crate::registry::views()
        .iter()
        .map(|views| (views.bundle, views.prefix))
        .collect();
    let problems: Vec<String> = rules::check_slots(&slot_claims(), &bundles, &views)
        .iter()
        .map(ToString::to_string)
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// Registers the space page; called from `src/routes/web.rs`. The JSON
/// interface comes from the registry (`commands.rs`).
pub fn routes(route: &mut Router) {
    route.middleware(Authenticate).group(|route| {
        route.get("/spaces/{space_id}", page::show);
    });
}

/// The stored class of a space; the table admits only V1 to V3.
#[must_use]
pub fn class_of(space: &Space) -> InformationClass {
    space.class.parse().unwrap_or(InformationClass::V3)
}

/// The spaces `user_id` sees, sorted by name: those whose team the user
/// may see (`OrgTree::can_see`).
///
/// # Errors
///
/// A database error.
pub async fn visible_spaces(user_id: u64) -> laravel::Result<Vec<Space>> {
    let viewer = units_of(user_id).await?;
    if viewer.is_empty() {
        return Ok(Vec::new());
    }
    let tree = load_tree().await?;
    let mut spaces: Vec<Space> = Space::query()
        .order_by(Space::id)
        .get()
        .await?
        .into_iter()
        .filter(|space| tree.can_see(&viewer, space.team_id))
        .collect();
    spaces.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    Ok(spaces)
}

/// The space `space_id` if `user_id` may see it, else `404`, so nobody
/// learns that a hidden space exists. Bundles call this before they touch
/// anything inside a space.
///
/// # Errors
///
/// `404`, or a database error.
pub async fn require_visible(user_id: u64, space_id: u64) -> laravel::Result<Space> {
    find_visible(user_id, space_id).await?.or_abort(404)
}

/// The space `space_id` if it exists and `user_id` may see it; `None`
/// alike for a hidden and an unknown space. For checks that answer with a
/// decision rather than `404` (channel authorization).
///
/// # Errors
///
/// A database error.
pub async fn find_visible(user_id: u64, space_id: u64) -> laravel::Result<Option<Space>> {
    let Some(space) = Space::find(space_id).await? else {
        return Ok(None);
    };
    let viewer = units_of(user_id).await?;
    let tree = load_tree().await?;
    Ok(tree.can_see(&viewer, space.team_id).then_some(space))
}

/// Create, rename and classify spaces of teams in the scope, and keep their
/// sections (#9 roles).
pub const SPACES_MANAGE: &str = "spaces.manage";

inventory::submit! {
    crate::roles::PermissionEntry {
        key: SPACES_MANAGE,
        root_only: false,
        description: "Create, rename and classify the spaces of teams in the scope and keep their sections.",
    }
}

/// Refuses (`403`) unless `user_id` holds `spaces.manage` for `team_id`.
async fn require_manager(user_id: u64, team_id: u64) -> laravel::Result<()> {
    let tree = load_tree().await?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, SPACES_MANAGE, team_id)
        .map_err(|error| crate::roles::refused(&error))
}

/// The slots of a space to show: filled by a bundle that is on for the
/// instance and the space, in slot order, with their links.
///
/// # Errors
///
/// A database error.
pub async fn slots_of(space_id: u64) -> laravel::Result<Vec<(Slot, String)>> {
    let claims = slot_claims();
    if claims.is_empty() {
        return Ok(Vec::new());
    }
    let switches = crate::registry::all_switches().await?;
    Ok(rules::visible_slots(&claims, space_id, |bundle| {
        switch_rules::is_on(bundle, Some(space_id), &switches, &crate::registry::depends_on)
    }))
}

/// A space as the interfaces show it, with its team's name.
fn summary(space: &Space, teams: &[OrgUnit]) -> Value {
    let team = teams.iter().find(|team| team.id == space.team_id);
    json!({
        "id": space.id,
        "name": space.name,
        "class": space.class,
        "team": { "id": space.team_id, "name": team.map(|team| team.name.as_str()) },
    })
}

/// The teams among `ids` whose names `user_id` may read: a team flagged
/// "möglicherweise V4" (or below one) is left out, so its name shows as `null` (#116).
async fn teams_shown_to(user_id: u64, ids: Vec<u64>) -> laravel::Result<Vec<OrgUnit>> {
    let hidden = crate::org::hidden_by_flag(user_id).await?;
    Ok(OrgUnit::query()
        .filter(OrgUnit::id.is_in(ids))
        .get()
        .await?
        .into_iter()
        .filter(|team| !hidden.contains(&team.id))
        .collect())
}

/// The space with its sections and visible slots, as `user_id` sees it.
async fn detail(user_id: u64, space: &Space) -> laravel::Result<Value> {
    let teams = teams_shown_to(user_id, vec![space.team_id]).await?;
    let sections = SpaceSection::query()
        .filter(SpaceSection::space_id.eq(space.id))
        .order_by(SpaceSection::id)
        .get()
        .await?;
    let slots: Vec<Value> = slots_of(space.id)
        .await?
        .into_iter()
        .map(|(slot, href)| json!({ "slot": slot.key(), "href": href }))
        .collect();
    let mut value = summary(space, &teams);
    value["sections"] = json!(
        sections
            .iter()
            .map(|section| json!({ "id": section.id, "name": section.name }))
            .collect::<Vec<_>>()
    );
    value["slots"] = json!(slots);
    Ok(value)
}

/// Advisory lock key shared by every write to the spaces tables.
const SPACES_WRITE_LOCK: i64 = 10;

/// Runs a change under one transaction-level lock, so two concurrent
/// requests cannot both pass a uniqueness check.
async fn locked<T: Send>(change: impl AsyncFnOnce() -> laravel::Result<T> + Send) -> laravel::Result<T> {
    let key = SPACES_WRITE_LOCK;
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        change().await
    })
    .await
}

fn rejected(error: &SpaceError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

/// Creates the space of a team after the core's checks: the unit is a
/// team without a space, the name fits, the zone admits the class. The
/// caller checks the rights; the console is the operator's door.
///
/// # Errors
///
/// `404` for an unknown unit, `422` for a refused space, or a database error.
pub async fn create_space(team_id: u64, name: &str, class: InformationClass) -> laravel::Result<Space> {
    locked(async || {
        let tree = load_tree().await?;
        let kind = tree.kind_of(team_id).or_abort(404)?;
        let taken = Space::query().filter(Space::team_id.eq(team_id)).count().await? > 0;
        rules::check_owner(kind.owns_services, taken).map_err(|error| rejected(&error))?;
        let name = rules::check_name(name).map_err(|error| rejected(&error))?;
        rules::check_class(None, class, crate::zones::ZONE).map_err(|error| rejected(&error))?;
        laravel::model::create!(Space {
            team_id: team_id,
            name: name,
            class: class.label()
        })
        .await
    })
    .await
}
