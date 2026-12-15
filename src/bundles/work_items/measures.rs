//! Measures across teams (#24, WI-09): work of several teams becomes one
//! measure with one work item per team; its forecast follows the slowest
//! open part. Every command addresses a measure through one of its work
//! items: who sees that work item sees the measure, with the parts whose
//! work items they see (the others are only counted).

use laravel::db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_bundle_work_items::measures::{self as rules, Forecast, MeasureError, Part};

use super::commands::item_space;
use super::links::{may_write, require_write};
use super::{KEY, Measure, MeasurePart};
use crate::bundles::gitlab_sync::items::{PREFIX, visible_item};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::models::User;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

/// One part as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartView {
    /// `WI-<n>`.
    pub item: String,
    pub number: u64,
    pub title: String,
    pub state: String,
    /// `ORG-<id>` of the team.
    pub team: String,
    /// The team's forecast, `YYYY-MM-DD`.
    pub forecast_on: Option<String>,
    /// Whether the reader may change this part (forecast, leave).
    pub may_write: bool,
}

/// The measure's forecast as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ForecastView {
    /// `done`, `on` (a day) or `unknown` (an open part has none).
    pub state: &'static str,
    pub date: Option<String>,
    /// `WI-<n>` of the slowest part, if the reader sees it.
    pub slowest: Option<String>,
    /// How many open parts have no forecast yet.
    pub missing: usize,
}

/// A measure as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeasureView {
    pub id: u64,
    pub title: String,
    /// The parts whose work items the reader sees, by number.
    pub parts: Vec<PartView>,
    /// How many parts the reader does not see (other teams' work).
    pub hidden: usize,
    pub forecast: ForecastView,
}

fn refused(error: MeasureError) -> laravel::Error {
    laravel::abort_with(error.status(), error.to_string())
}

async fn part_of(item: u64) -> laravel::Result<Option<MeasurePart>> {
    MeasurePart::first_where(MeasurePart::work_item_id.eq(item)).await
}

async fn parts_of(measure: u64) -> laravel::Result<Vec<MeasurePart>> {
    MeasurePart::query()
        .filter(MeasurePart::measure_id.eq(measure))
        .order_by(MeasurePart::work_item_id)
        .get()
        .await
}

/// The rule's view of stored parts.
async fn rule_parts(parts: &[MeasurePart]) -> laravel::Result<Vec<Part>> {
    let ids: Vec<u64> = parts.iter().map(|part| part.work_item_id).collect();
    let items = WorkItem::query().filter(WorkItem::id.is_in(&ids)).get().await?;
    Ok(parts
        .iter()
        .map(|part| Part {
            item: part.work_item_id,
            team: part.org_unit_id,
            done: items
                .iter()
                .any(|item| item.id == part.work_item_id && item.state == "closed"),
            forecast: part.forecast_on.clone(),
        })
        .collect())
}

fn reference(number: u64) -> String {
    format!("{PREFIX}-{number}")
}

/// The measure `item` is part of, as `user` sees it; `None` if it is part
/// of none.
///
/// # Errors
///
/// A database error.
pub async fn measure_of(user: &User, item: &WorkItem) -> laravel::Result<Option<MeasureView>> {
    let Some(part) = part_of(item.id).await? else {
        return Ok(None);
    };
    let Some(measure) = Measure::find(part.measure_id).await? else {
        return Ok(None);
    };
    let stored = parts_of(measure.id).await?;
    let all = rule_parts(&stored).await?;
    let mut parts = Vec::new();
    for part in &stored {
        let Ok(other) = visible_item(user, part.work_item_id).await else {
            continue;
        };
        parts.push(PartView {
            item: reference(other.id),
            number: other.id,
            may_write: may_write(user, &other).await?,
            title: other.title,
            state: other.state,
            team: format!("ORG-{}", part.org_unit_id),
            forecast_on: part.forecast_on.clone(),
        });
    }
    let seen = |number: u64| parts.iter().any(|part| part.number == number);
    let forecast = match rules::forecast(&all) {
        Forecast::Done => ForecastView {
            state: "done",
            date: None,
            slowest: None,
            missing: 0,
        },
        Forecast::On { date, slowest } => ForecastView {
            state: "on",
            date: Some(date),
            slowest: seen(slowest).then(|| reference(slowest)),
            missing: 0,
        },
        Forecast::Unknown { missing } => ForecastView {
            state: "unknown",
            date: None,
            slowest: None,
            missing: missing.len(),
        },
    };
    Ok(Some(MeasureView {
        id: measure.id,
        title: measure.title,
        hidden: stored.len() - parts.len(),
        parts,
        forecast,
    }))
}

/// Stores `item` as a part of `measure`, unless it or its team is in the
/// measure already (one statement, so two requests at once cannot both
/// pass).
async fn insert_part(measure: u64, item: &WorkItem) -> laravel::Result<()> {
    let (measure, work_item, team) = (
        measure.cast_signed(),
        item.id.cast_signed(),
        item.org_unit_id.cast_signed(),
    );
    let now = laravel::now().timestamp();
    let id = db::query!(
        "INSERT INTO measure_parts (measure_id, work_item_id, org_unit_id, created_at, updated_at)
         VALUES ({measure}, {work_item}, {team}, {now}, {now})
         ON CONFLICT DO NOTHING RETURNING id"
    )
    .insert_returning_id()
    .await?;
    if id.is_some() {
        return Ok(());
    }
    // Lost a race: tell which rule the other request took.
    if part_of(item.id).await?.is_some() {
        Err(refused(MeasureError::AlreadyInMeasure))
    } else {
        Err(refused(MeasureError::SameTeam))
    }
}

fn item_schema(extra: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "item_id": { "type": "integer", "minimum": 1 } });
    if let (Some(target), Some(extra)) = (properties.as_object_mut(), extra.as_object()) {
        target.extend(extra.clone());
    }
    let mut needed = vec!["item_id"];
    needed.extend_from_slice(required);
    json!({ "type": "object", "properties": properties, "required": needed, "additionalProperties": false })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.measure.show", method: Method::Get, path: "/api/work-items/{item_id}/measure",
        status: 200,
        description: "The measure across teams a work item is part of (`measure`, null if none): its title, the \
            parts the caller sees (one work item per team, with the team's forecast), how many parts are hidden, \
            and the forecast of the measure, which follows the slowest open part.",
        input_schema: || item_schema(json!({}), &[]), run: show,
    }
}
inventory::submit! { CommandSpace { command: "work_items.measure.show", space: SpaceOf::Object(item_space) } }
inventory::submit! {
    ShowsNoPersons { command: "work_items.measure.show", reason: "a measure: work items, teams, days (#24)" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.measure.store", method: Method::Post, path: "/api/work-items/{item_id}/measure",
        status: 201,
        description: "Starts a measure across teams with this work item as its first part (`title`, 1 to 200 \
            characters). 409 if the work item is part of a measure already. Needs gitlab_sync.items.write on its unit.",
        input_schema: || item_schema(
            json!({ "title": { "type": "string", "minLength": 1, "maxLength": rules::MAX_TITLE_CHARS } }),
            &["title"],
        ),
        run: store,
    }
}
inventory::submit! { CommandSpace { command: "work_items.measure.store", space: SpaceOf::Object(item_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.measure.parts.store", method: Method::Post,
        path: "/api/work-items/{item_id}/measure/parts", status: 201,
        description: "Adds the work item `item` (its number) of another team to the measure of this work item: one \
            work item per team, at most 20 teams, a work item in one measure only. Needs gitlab_sync.items.write on \
            both work items' units.",
        input_schema: || item_schema(json!({ "item": { "type": "integer", "minimum": 1 } }), &["item"]),
        run: add,
    }
}
inventory::submit! { CommandSpace { command: "work_items.measure.parts.store", space: SpaceOf::Object(item_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.measure.update", method: Method::Patch, path: "/api/work-items/{item_id}/measure",
        status: 200,
        description: "Sets the team's forecast of this work item's part of its measure (`forecast_on`, a day \
            YYYY-MM-DD, or null). Needs gitlab_sync.items.write on its unit.",
        input_schema: || item_schema(
            json!({ "forecast_on": { "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" } }),
            &["forecast_on"],
        ),
        run: update,
    }
}
inventory::submit! { CommandSpace { command: "work_items.measure.update", space: SpaceOf::Object(item_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.measure.destroy", method: Method::Delete,
        path: "/api/work-items/{item_id}/measure", status: 200,
        description: "Takes this work item out of its measure; a measure without parts is removed. Needs \
            gitlab_sync.items.write on its unit.",
        input_schema: || item_schema(json!({}), &[]), run: destroy,
    }
}
inventory::submit! { CommandSpace { command: "work_items.measure.destroy", space: SpaceOf::Object(item_space) } }

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        Ok(json!({ "measure": measure_of(&call.user, &item).await? }))
    })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    /// A blank title arrives as `null`.
    title: Option<String>,
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, &item).await?;
        let input: StoreInput = call.input()?;
        let title = rules::check_title(input.title.as_deref().unwrap_or_default()).map_err(refused)?;
        let started = item.clone();
        db::transaction(async |_| {
            let measure = laravel::model::create!(Measure { title: title.clone() }).await?;
            insert_part(measure.id, &started).await
        })
        .await?;
        to_json(measure_of(&call.user, &item).await?)
    })
}

#[derive(Debug, Deserialize)]
struct AddInput {
    item: u64,
}

fn add(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, &item).await?;
        let input: AddInput = call.input()?;
        let part = part_of(item.id)
            .await?
            .ok_or_else(|| refused(MeasureError::NoMeasure))?;
        // Unknown and hidden look alike.
        let joining = visible_item(&call.user, input.item)
            .await
            .map_err(|_| laravel::abort_with(422, "Kein sichtbares Arbeitspaket mit dieser Nummer."))?;
        require_write(&call.user, &joining).await?;
        if part_of(joining.id).await?.is_some() {
            return Err(refused(MeasureError::AlreadyInMeasure));
        }
        let joined = joining.clone();
        db::transaction(async |_| {
            let parts = rule_parts(&parts_of(part.measure_id).await?).await?;
            rules::check_new_part(&parts, joined.org_unit_id).map_err(refused)?;
            insert_part(part.measure_id, &joined).await
        })
        .await?;
        to_json(measure_of(&call.user, &item).await?)
    })
}

#[derive(Debug, Deserialize)]
struct UpdateInput {
    forecast_on: Option<String>,
}

fn update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, &item).await?;
        let input: UpdateInput = call.input()?;
        let forecast = input
            .forecast_on
            .as_deref()
            .map(rules::check_date)
            .transpose()
            .map_err(refused)?;
        let mut part = part_of(item.id)
            .await?
            .ok_or_else(|| refused(MeasureError::NoMeasure))?;
        laravel::model::update!(part { forecast_on: forecast }).await?;
        to_json(measure_of(&call.user, &item).await?)
    })
}

fn destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, &item).await?;
        let part = part_of(item.id)
            .await?
            .ok_or_else(|| refused(MeasureError::NoMeasure))?;
        db::transaction(async |_| {
            MeasurePart::query()
                .filter(MeasurePart::id.eq(part.id))
                .delete()
                .await?;
            if parts_of(part.measure_id).await?.is_empty() {
                Measure::query()
                    .filter(Measure::id.eq(part.measure_id))
                    .delete()
                    .await?;
            }
            Ok::<_, laravel::Error>(())
        })
        .await?;
        Ok(json!({ "left": part.measure_id }))
    })
}
