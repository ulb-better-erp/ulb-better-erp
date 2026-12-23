//! The persons of a service draft (SLC-09.1, SLC-09.2,
//! `okf/requirements/slc/SLC-09.md`); the rules are
//! `ulb_bundle_service_catalog::parties`.
//!
//! * **See them:** whoever reads the draft, each person only if the viewer
//!   sees that person (RCH-02); its editors also see who submitted it as
//!   an idea (SLC-09.3). The register and the record name nobody.
//! * **Name them:** [`super::MANAGE`] on the unit that looks after the
//!   draft; only persons the editor sees, anyone else is refused like an
//!   unknown account. Naming replaces the set; persons the editor does not
//!   see stay, except a product owner or project lead named anew.
//! * **A new draft** has its creator as product owner unless they name
//!   another.

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use serde_json::{Value, json};
use ulb_bundle_service_catalog::parties::{self as rules, Naming, Role};
use ulb_core::{Classified, InformationClass};

use super::{KEY, ServiceParty, find, manages};
use crate::models::User;
use crate::org::{OrgUnitMember, persons_seen_by};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, to_json};

/// A party names a draft and an account: intranet data like a draft's
/// writers [D].
impl Classified for ServiceParty {
    const CLASS: InformationClass = InformationClass::V2;
}

/// One person of a draft as the viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartyView {
    pub user_id: u64,
    pub name: String,
    /// `product_owner`, `project_lead` or `expert`.
    pub role: &'static str,
    /// The decision point of an expert.
    pub point: Option<u8>,
    pub label: String,
}

/// A person an editor may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: u64,
    pub name: String,
}

/// The persons of a draft and, for an editor, whom they may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Parties {
    pub parties: Vec<PartyView>,
    pub may_edit: bool,
    /// Empty unless `may_edit`.
    pub choices: Vec<Choice>,
}

/// The persons `user_id` sees: the ones they may name (RCH-02).
pub(super) async fn nameable(user_id: u64) -> laravel::Result<BTreeSet<u64>> {
    let members: BTreeSet<u64> = OrgUnitMember::query()
        .pluck(OrgUnitMember::user_id)
        .await?
        .into_iter()
        .chain([user_id])
        .collect();
    persons_seen_by(user_id, &members).await
}

fn role_of(row: &ServiceParty) -> Option<Role> {
    let point = u8::try_from(row.point).ok().filter(|point| *point > 0);
    Role::parse(&row.role, point)
}

fn refused(problems: &[String]) -> laravel::Error {
    laravel::abort_with(422, problems.join("; "))
}

/// Checks that `creator_id` may name `product_owner` on a new draft.
///
/// # Errors
///
/// `422` for an account they may not name; a database error.
pub(super) async fn check_owner(creator_id: u64, product_owner: u64) -> laravel::Result<()> {
    let nameable = nameable(creator_id).await?;
    let naming = Naming {
        product_owner: Some(product_owner),
        ..Naming::default()
    };
    rules::check(&naming, |person| nameable.contains(&person)).map_err(|problems| refused(&problems))?;
    Ok(())
}

/// Stores `user_id` as a stakeholder of draft `id`.
///
/// # Errors
///
/// A database error.
pub(super) async fn add_stakeholder(id: u64, user_id: u64) -> laravel::Result<()> {
    let (now, role) = (laravel::now().timestamp(), Role::Stakeholder.key());
    db::query!(
        "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
         VALUES ({id}, {user_id}, {role}, 0, {now}, {now})
         ON CONFLICT DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}

/// Stores `product_owner` as the product owner of the new draft `id`.
///
/// # Errors
///
/// A database error.
pub(super) async fn start(id: u64, product_owner: u64) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
         VALUES ({id}, {product_owner}, 'product_owner', 0, {now}, {now})"
    )
    .statement()
    .await?;
    Ok(())
}

/// The persons of draft `id` as `user_id` sees them, in role order.
///
/// # Errors
///
/// `404` for a draft they may not read; a database error.
pub async fn list(user_id: u64, id: u64) -> laravel::Result<Parties> {
    let row = find(user_id, id).await?;
    let may_edit = manages(user_id, row.owner_unit_id).await?;
    let nameable = nameable(user_id).await?;
    let mut parties = Vec::new();
    let mut rows = ServiceParty::query()
        .filter(ServiceParty::service_id.eq(id))
        .get()
        .await?;
    rows.sort_by_key(|row| (role_of(row), row.id));
    for row in rows {
        let Some(role) = role_of(&row) else { continue };
        // RCH-02: a person the viewer does not see stays out; who submitted
        // an idea turned to the unit, so its editors see them (SLC-09.3).
        let addressed = may_edit && role == Role::Stakeholder;
        if !addressed && !nameable.contains(&row.user_id) {
            continue;
        }
        let Some(user) = User::find(row.user_id).await? else {
            continue;
        };
        parties.push(PartyView {
            user_id: user.id,
            name: user.name,
            role: role.key(),
            point: role.point(),
            label: role.label(),
        });
    }
    let mut choices = Vec::new();
    if may_edit {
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
        may_edit,
        choices,
    })
}

/// Names the persons of draft `id`, replacing the ones named before.
///
/// # Errors
///
/// `404` for a draft the editor may not read, `403` without
/// [`super::MANAGE`], `422` naming each refused field; a database error.
pub async fn update(user_id: u64, id: u64, naming: &Naming) -> laravel::Result<Parties> {
    let row = find(user_id, id).await?;
    if !manages(user_id, row.owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {} on the unit", super::MANAGE)));
    }
    let nameable = nameable(user_id).await?;
    let mut rows: Vec<(u64, Role)> =
        rules::check(naming, |person| nameable.contains(&person)).map_err(|problems| refused(&problems))?;
    // Persons the editor does not see stay: they could neither see nor
    // name them again (RCH-02). A product owner or project lead named
    // anew replaces a hidden one.
    let lead_named = naming.project_lead.is_some();
    rows.extend(
        ServiceParty::query()
            .filter(ServiceParty::service_id.eq(id))
            .get()
            .await?
            .iter()
            .filter_map(|row| role_of(row).map(|role| (row.user_id, role)))
            // Stakeholders come with ideas and feedback, never with a naming.
            .filter(|(person, role)| *role == Role::Stakeholder || !nameable.contains(person))
            .filter(|(_, role)| *role != Role::ProductOwner && !(lead_named && *role == Role::ProjectLead)),
    );
    db::transaction(async |_tx| {
        // One naming at a time per draft: a parallel one waits and then
        // replaces this one whole.
        db::query!("SELECT id FROM services WHERE id = {id} FOR UPDATE")
            .statement()
            .await?;
        db::query!("DELETE FROM service_parties WHERE service_id = {id}")
            .statement()
            .await?;
        let now = laravel::now().timestamp();
        for &(person, role) in &rows {
            let (key, point) = (role.key(), i32::from(role.point().unwrap_or(0)));
            db::query!(
                "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
                 VALUES ({id}, {person}, {key}, {point}, {now}, {now})
                 ON CONFLICT DO NOTHING"
            )
            .statement()
            .await?;
        }
        Ok(())
    })
    .await?;
    list(user_id, id).await
}

fn service_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "The service's number: SV-7 is 7" })
}

fn account() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.parties", method: Method::Get, path: "/api/services/{service}/parties",
        status: 200,
        description: "The persons of a service draft (SLC-09): product owner, project lead and the expert group of \
            each decision point, and stakeholders who submitted it as an idea; each with the name if the caller sees \
            that person, editors also see the stakeholders; for an editor also whom they may name. For whoever reads \
            the draft.",
        input_schema: || json!({
            "type": "object",
            "properties": { "service": service_property() },
            "required": ["service"],
            "additionalProperties": false,
        }),
        run: run_list,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.parties", space: SpaceOf::Object(super::commands::no_space_of_service) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.parties.update", method: Method::Put,
        path: "/api/services/{service}/parties", status: 200,
        description: "Names the persons of a service draft, replacing the ones before: product_owner (required), \
            project_lead (or null) and experts, one entry per decision point 1 to 4 with at most 12 accounts. Only \
            persons the caller sees can be named. Experts advise; the approval rule decides. Needs \
            service_catalog.manage on the unit that looks after the draft.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "service": service_property(),
                "product_owner": account(),
                "project_lead": { "type": ["integer", "null"], "minimum": 1 },
                "experts": {
                    "type": "array",
                    "maxItems": 4,
                    "items": {
                        "type": "object",
                        "properties": {
                            "point": { "type": "integer", "minimum": 1, "maximum": 4 },
                            "accounts": { "type": "array", "items": account(), "maxItems": 12 },
                        },
                        "required": ["point", "accounts"],
                        "additionalProperties": false,
                    },
                },
            },
            "required": ["service", "product_owner"],
            "additionalProperties": false,
        }),
        run: run_update,
    }
}
inventory::submit! {
    CommandSpace {
        command: "service_catalog.parties.update",
        space: SpaceOf::Object(super::commands::no_space_of_service),
    }
}

fn run_list(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(list(call.user.id, call.id("service")?).await?) })
}

fn naming_of(call: &Call) -> Naming {
    let id = |value: &Value| value.as_u64();
    let experts = call
        .input
        .get("experts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let point = u8::try_from(entry.get("point")?.as_u64()?).ok()?;
            let accounts = entry.get("accounts")?.as_array()?.iter().filter_map(id).collect();
            Some((point, accounts))
        })
        .collect();
    Naming {
        product_owner: call.input.get("product_owner").and_then(id),
        project_lead: call.input.get("project_lead").and_then(id),
        experts,
    }
}

fn run_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let naming = naming_of(&call);
        to_json(update(call.user.id, call.id("service")?, &naming).await?)
    })
}
