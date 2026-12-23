//! Service ideas from anyone in the library (SLC-09.3, SLC-09.4,
//! `okf/requirements/slc/SLC-09.md`).
//!
//! * **Intake:** a unit that owns services opens an idea intake ([`MANAGE`]
//!   on it); whoever opens it becomes product owner of each idea. A closed
//!   intake, or one of a unit hidden from the caller, answers `404`.
//! * **Submit:** any account in a unit submits a name and a short
//!   description to an open intake; it becomes a private draft in phase 1
//!   with the submitter as stakeholder. At most [`MAX_OPEN_IDEAS`] ideas of
//!   one person wait in phase 1 at once.
//! * **Duplicate hint:** submitting answers, and `service_catalog.similar`
//!   lists, the services the caller may read whose name is similar; a
//!   service they may not read never appears.
//! * **Own ideas:** the submitter reads a narrow view of each idea (name,
//!   short description, phase), never the whole record; the stakeholder
//!   portal shows them.

use serde::Serialize;
use serde_json::{Map, Value, json};
use ulb_bundle_service_catalog::api::{VISIBILITY, Visibility};
use ulb_bundle_service_catalog::parties::{Role, similar as similar_names};
use ulb_bundle_service_catalog::phase::Phase;
use ulb_core::{Classified, InformationClass};

use super::{
    KEY, MANAGE, PREFIX, Service, ServiceIdeaIntake, ServiceParty, insert_draft, manages, parties, phase_of,
    readable_rows, service_id, text,
};
use crate::org::{hidden_by_flag, load_tree, require_unit, units_of};
use crate::registry::navigation::PortalSection;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

/// Most ideas of one person waiting in phase 1 at once [V].
pub const MAX_OPEN_IDEAS: usize = 20;

/// Most submitted ideas waiting in phase 1 at one intake [V]: ideas never
/// fill the catalog's limit for the teams.
pub const MAX_WAITING_PER_INTAKE: usize = 100;

/// Advisory lock classes: one person's ideas, one intake's ideas.
const PERSON_LOCK: i32 = 7091;
const INTAKE_LOCK: i32 = 7092;

/// An intake names a unit and the account that opened it: intranet data
/// [D].
impl Classified for ServiceIdeaIntake {
    const CLASS: InformationClass = InformationClass::V2;
}

/// An open intake as a submitter sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntakeView {
    pub owner_unit_id: u64,
    /// The name its opener gave it; the unit's own name stays out, as at
    /// the requirement intake.
    pub name: String,
}

/// A service the duplicate hint names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Similar {
    pub id: u64,
    pub service_id: String,
    pub name: String,
}

/// An idea as its submitter sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdeaView {
    pub id: u64,
    pub service_id: String,
    pub name: String,
    pub short_description: String,
    pub phase_label: &'static str,
    pub segment_label: &'static str,
}

/// What a submitted idea answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Submitted {
    pub idea: IdeaView,
    pub similar: Vec<Similar>,
}

/// The open intakes `user_id` may submit to, by unit name.
///
/// # Errors
///
/// A database error.
pub async fn intakes(user_id: u64) -> laravel::Result<Vec<IntakeView>> {
    if units_of(user_id).await?.is_empty() {
        return Ok(Vec::new());
    }
    let hidden = hidden_by_flag(user_id).await?;
    let mut out = Vec::new();
    for intake in ServiceIdeaIntake::query()
        .filter(ServiceIdeaIntake::open.eq(true))
        .get()
        .await?
    {
        if !hidden.contains(&intake.owner_unit_id) && live(&intake).await? {
            out.push(IntakeView {
                owner_unit_id: intake.owner_unit_id,
                name: intake.name,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.owner_unit_id.cmp(&b.owner_unit_id)));
    Ok(out)
}

/// Whether an open intake still takes ideas: its unit owns services and
/// its opener, who becomes product owner, is active and still manages it.
async fn live(intake: &ServiceIdeaIntake) -> laravel::Result<bool> {
    if load_tree().await?.check_service_owner(intake.owner_unit_id).is_err() {
        return Ok(false);
    }
    let active = crate::models::User::find(intake.opened_by)
        .await?
        .is_some_and(|user| user.disabled_at.is_none());
    Ok(active && manages(intake.opened_by, intake.owner_unit_id).await?)
}

/// Opens (with `name`) or closes the intake of `owner_unit_id`.
///
/// # Errors
///
/// `404` for an unknown or hidden unit, `403` without [`MANAGE`] on it,
/// `422` for a unit that cannot own services or a name not 1 to 80
/// characters; a database error.
pub async fn set_intake(user_id: u64, owner_unit_id: u64, name: &str, open: bool) -> laravel::Result<Vec<IntakeView>> {
    require_unit(user_id, owner_unit_id).await?;
    if !manages(user_id, owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the unit")));
    }
    let name = name.trim();
    if open {
        load_tree()
            .await?
            .check_service_owner(owner_unit_id)
            .map_err(|error| laravel::abort_with(422, error.to_string()))?;
        if !(1..=80).contains(&name.chars().count()) || name.chars().any(char::is_control) {
            return Err(laravel::abort_with(
                422,
                "name: 1 to 80 characters, no control characters",
            ));
        }
    }
    let now = laravel::now().timestamp();
    if open {
        laravel::db::query!(
            "INSERT INTO service_idea_intakes (owner_unit_id, name, opened_by, open, created_at, updated_at)
             VALUES ({owner_unit_id}, {name}, {user_id}, TRUE, {now}, {now})
             ON CONFLICT (owner_unit_id) DO UPDATE SET name = {name}, opened_by = {user_id}, open = TRUE,
                 updated_at = {now}"
        )
        .statement()
        .await?;
    } else {
        laravel::db::query!(
            "UPDATE service_idea_intakes SET open = FALSE, updated_at = {now} WHERE owner_unit_id = {owner_unit_id}"
        )
        .statement()
        .await?;
    }
    intakes(user_id).await
}

/// The services `user_id` may read whose name is like `name`, leaving out
/// service `except`.
///
/// # Errors
///
/// A database error.
pub async fn similar(user_id: u64, name: &str, except: Option<u64>) -> laravel::Result<Vec<Similar>> {
    let candidates: Vec<(u64, String)> = readable_rows(user_id)
        .await?
        .into_iter()
        .filter(|row| Some(row.id) != except)
        .map(|row| (row.id, text(&row.field_values.0, "name")))
        .collect();
    Ok(similar_names(name, &candidates)
        .into_iter()
        .map(|id| Similar {
            id: *id,
            service_id: service_id(*id),
            name: candidates
                .iter()
                .find(|(other, _)| other == id)
                .map(|(_, name)| name.clone())
                .unwrap_or_default(),
        })
        .collect())
}

fn idea_view(row: &Service) -> laravel::Result<IdeaView> {
    let phase = phase_of(row)?;
    let segment = ulb_bundle_service_catalog::parties::Segment::of(phase);
    Ok(IdeaView {
        id: row.id,
        service_id: service_id(row.id),
        name: text(&row.field_values.0, "name"),
        short_description: text(&row.field_values.0, "shortDescription"),
        phase_label: phase.label(),
        segment_label: segment.label(),
    })
}

/// The ideas `user_id` submitted: drafts they created and are stakeholder
/// of, newest first. Being asked for feedback (SLC-09.10) makes no idea.
///
/// # Errors
///
/// A database error.
pub async fn mine(user_id: u64) -> laravel::Result<Vec<IdeaView>> {
    let ids: Vec<u64> = ServiceParty::query()
        .filter(ServiceParty::user_id.eq(user_id) & ServiceParty::role.eq(Role::Stakeholder.key()))
        .pluck(ServiceParty::service_id)
        .await?;
    let hidden = hidden_by_flag(user_id).await?;
    let rows: Vec<Service> = Service::query()
        .filter(Service::id.is_in(ids) & Service::created_by.eq(user_id))
        .get()
        .await?
        .into_iter()
        .filter(|row| !hidden.contains(&row.owner_unit_id))
        .collect();
    let mut rows = crate::v4_flags::retain_visible(user_id, PREFIX, rows, |row| row.id).await?;
    rows.sort_by_key(|row| std::cmp::Reverse(row.id));
    rows.iter().map(idea_view).collect()
}

/// `user_id` submits an idea `name` with `short` to the intake of
/// `owner_unit_id`.
///
/// # Errors
///
/// `403` for an account in no unit, `404` for an unknown, hidden or closed
/// intake, `422` for refused values or too many waiting ideas; a database
/// error.
pub async fn submit(user_id: u64, owner_unit_id: u64, name: &str, short: &str) -> laravel::Result<Submitted> {
    if units_of(user_id).await?.is_empty() {
        return Err(laravel::abort_with(403, "ideas come from accounts of the library"));
    }
    require_unit(user_id, owner_unit_id).await?;
    let id = laravel::db::transaction(async |_| {
        // Person first, then intake: every submit takes them in this order.
        laravel::db::query!(
            "SELECT pg_advisory_xact_lock({PERSON_LOCK}, CAST({user_id} AS integer)),
                    pg_advisory_xact_lock({INTAKE_LOCK}, CAST({owner_unit_id} AS integer))"
        )
        .statement()
        .await?;
        let intake = ServiceIdeaIntake::query()
            .filter(ServiceIdeaIntake::owner_unit_id.eq(owner_unit_id) & ServiceIdeaIntake::open.eq(true))
            .first()
            .await?;
        let intake = match intake {
            Some(intake) if live(&intake).await? => intake,
            _ => return Err(laravel::abort_with(404, "no open idea intake")),
        };
        if waiting(Some(user_id), None).await? >= MAX_OPEN_IDEAS {
            return Err(laravel::abort_with(
                422,
                format!("at most {MAX_OPEN_IDEAS} of your ideas wait in phase 1 at once"),
            ));
        }
        if waiting(None, Some(owner_unit_id)).await? >= MAX_WAITING_PER_INTAKE {
            return Err(laravel::abort_with(
                422,
                format!("this intake holds at most {MAX_WAITING_PER_INTAKE} waiting ideas"),
            ));
        }
        let mut values = Map::new();
        values.insert("name".to_owned(), Value::from(name));
        values.insert("shortDescription".to_owned(), Value::from(short));
        // An idea is private to the unit that takes it.
        values.insert(VISIBILITY.to_owned(), Value::from(Visibility::Private.word()));
        let id = insert_draft(user_id, owner_unit_id, &values).await?;
        parties::start(id, intake.opened_by).await?;
        parties::add_stakeholder(id, user_id).await?;
        Ok(id)
    })
    .await?;
    let row = Service::find(id).await?.ok_or_else(|| laravel::abort(500))?;
    Ok(Submitted {
        idea: idea_view(&row)?,
        similar: similar(user_id, name, Some(id)).await?,
    })
}

/// Submitted ideas still in phase 1: of `person`, or at the intake of
/// `unit`. An idea is a draft whose creator is its stakeholder; being asked
/// for feedback does not count.
async fn waiting(person: Option<u64>, unit: Option<u64>) -> laravel::Result<usize> {
    let (role, phase) = (Role::Stakeholder.key(), Phase::Idea.key());
    let (person, unit) = (person.map(u64::cast_signed), unit.map(u64::cast_signed));
    let count: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM services s
         WHERE s.phase = {phase}
           AND ({person} IS NULL OR s.created_by = {person})
           AND ({unit} IS NULL OR s.owner_unit_id = {unit})
           AND EXISTS (SELECT 1 FROM service_parties p
                       WHERE p.service_id = s.id AND p.role = {role} AND p.user_id = s.created_by)"
    )
    .scalar()
    .await?;
    Ok(usize::try_from(count.unwrap_or(0)).unwrap_or(usize::MAX))
}

inventory::submit! {
    PortalSection {
        bundle: KEY,
        key: "service_ideas",
        load: |user_id| Box::pin(async move {
            Ok(json!({ "intakes": intakes(user_id).await?, "ideas": mine(user_id).await? }))
        }),
    }
}

fn unit_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "The unit that owns services and takes the ideas" })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.intakes", method: Method::Get, path: "/api/service-intakes", status: 200,
        description: "The open idea intakes the caller may submit service ideas to (SLC-09.3): unit and name.",
        input_schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        run: |call| Box::pin(async move { Ok(json!({ "intakes": to_json(intakes(call.user.id).await?)? })) }),
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.intakes", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.intakes", reason: "units and intake names, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.intakes.set", method: Method::Put, path: "/api/service-intakes",
        status: 200,
        description: "Opens (open true, with a name) or closes the idea intake of a unit that owns services \
            (SLC-09.3). Whoever opens it becomes product owner of each idea. Needs service_catalog.manage on the unit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "owner_unit_id": unit_property(),
                "name": { "type": "string", "maxLength": 80 },
                "open": { "type": "boolean" },
            },
            "required": ["owner_unit_id", "open"],
            "additionalProperties": false,
        }),
        run: run_set_intake,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.intakes.set", space: SpaceOf::Object(super::commands::no_space_of_unit) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.ideas", method: Method::Get, path: "/api/service-ideas", status: 200,
        description: "The service ideas the caller submitted or is stakeholder of (SLC-09.3): name, short \
            description and phase, newest first.",
        input_schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        run: |call| Box::pin(async move { Ok(json!({ "ideas": to_json(mine(call.user.id).await?)? })) }),
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.ideas", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.ideas", reason: "the caller's own ideas, never another account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.ideas.submit", method: Method::Post, path: "/api/service-ideas",
        status: 201,
        description: "Submits a service idea to the open intake of a unit (SLC-09.3): a private draft in phase 1 \
            with the caller as stakeholder. Answers the idea and the services the caller may read with a similar \
            name (SLC-09.4). For accounts of the library; at most 20 waiting ideas per person.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "owner_unit_id": unit_property(),
                "name": { "type": "string", "minLength": 1, "maxLength": 120 },
                "short_description": { "type": "string", "minLength": 1, "maxLength": 300 },
            },
            "required": ["owner_unit_id", "name", "short_description"],
            "additionalProperties": false,
        }),
        run: run_submit,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.ideas.submit", space: SpaceOf::Object(super::commands::no_space_of_unit) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.similar", method: Method::Get, path: "/api/service-similar", status: 200,
        description: "The services the caller may read whose name is similar to name (SLC-09.4): they share a word \
            of four letters or more, or one name holds the other.",
        input_schema: || json!({
            "type": "object",
            "properties": { "name": { "type": "string", "minLength": 1, "maxLength": 120 } },
            "required": ["name"],
            "additionalProperties": false,
        }),
        run: |call| Box::pin(async move {
            let name = call.input.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            Ok(json!({ "services": to_json(similar(call.user.id, &name, None).await?)? }))
        }),
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.similar", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.similar", reason: "services name units and functions, never an account" }
}

fn input_text(call: &Call, key: &str) -> String {
    call.input
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn run_set_intake(call: Call) -> CommandFuture {
    Box::pin(async move {
        let open = call.input.get("open").and_then(Value::as_bool).unwrap_or(false);
        let list = set_intake(
            call.user.id,
            call.id("owner_unit_id")?,
            &input_text(&call, "name"),
            open,
        )
        .await?;
        Ok(json!({ "intakes": to_json(list)? }))
    })
}

fn run_submit(call: Call) -> CommandFuture {
    Box::pin(async move {
        let submitted = submit(
            call.user.id,
            call.id("owner_unit_id")?,
            &input_text(&call, "name"),
            &input_text(&call, "short_description"),
        )
        .await?;
        to_json(submitted)
    })
}
