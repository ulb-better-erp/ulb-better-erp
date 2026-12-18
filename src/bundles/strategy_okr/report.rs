//! Second slice of the bundle `strategy-okr` (#99; STR-08 to STR-10): the
//! team's check-ins that feed the central report, the work items of a
//! measure as numbers only, and the quarter a measure is planned for (the
//! roadmap). The report and the roadmap read the same overview as `/okr`
//! (`strategy_okr.index`); these are the writes behind them.
//!
//! * **Check-in:** every member of the unit and every writer of its OKR
//!   (`Sight::checks_in`); it records the value with a note and sets the
//!   key result's value reached. A check-in is not a change of the plan:
//!   the release stays, and the one checking in does not become a writer
//!   of the set (the four-eyes rule of the release looks at plan writes).
//! * **Work items of a measure:** set by a writer of the unit, each named
//!   by its ID and seen by the writer; readers get counts only.

use std::collections::BTreeMap;

use laravel::db;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_strategy_okr::{self as rules, OkrError};

use super::commands::{
    checked, id, key_result_space, measure_space, names, number, okr_command, parse_period, path_id, schema, text,
    visible_key_result, visible_measure,
};
use super::{
    ItemCounts, KEY, OkrCheckIn, OkrKeyResult, OkrMeasure, OkrMeasureItem, Sight, objective_view, refused,
    take_back_release,
};
use crate::bundles::gitlab_sync::items::{PREFIX as ITEM_PREFIX, visible_item};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, to_json};

okr_command!(
    "strategy_okr.check_ins.store",
    Method::Post,
    "/api/okr/key-results/{key_result_id}/check-ins",
    201,
    "Checks in a key result (STR-08): the value reached (`value`) with an optional `note` of the team (up to \
        1000 characters). Every member of the key result's unit may, as may a holder of strategy_okr.write \
        there. The release stays; the central report shows the latest check-in, its change and stale ones.",
    schema(
        json!({ "key_result_id": id(), "value": number(), "note": text(rules::report::MAX_NOTE_CHARS) }),
        &["key_result_id", "value"],
    ),
    run_check_in_store,
    SpaceOf::Object(key_result_space)
);

okr_command!(
    "strategy_okr.measures.update",
    Method::Patch,
    "/api/okr/measures/{measure_id}",
    200,
    "Changes a measure's `title`, `description` or `quarter` (the quarter it is planned for inside its \
        objective's period, such as 2027-Q2; empty or null: unplanned). Needs strategy_okr.write on its unit; \
        takes back the unit's release.",
    schema(
        json!({
            "measure_id": id(), "title": text(rules::MAX_TITLE_CHARS),
            "description": text(rules::MAX_DESCRIPTION_CHARS), "quarter": { "type": ["string", "null"], "maxLength": 16 },
        }),
        &["measure_id"],
    ),
    run_measure_update,
    SpaceOf::Object(measure_space)
);

okr_command!(
    "strategy_okr.measures.items.update",
    Method::Put,
    "/api/okr/measures/{measure_id}/items",
    200,
    "Sets the work items of a measure (`items`: IDs such as WI-12, at most 50; an empty list removes all). \
        Each must be a work item you see. Readers see them only as numbers: total, open, done (STR-09). Needs \
        strategy_okr.write on the measure's unit; the release stays.",
    schema(
        json!({
            "measure_id": id(),
            "items": { "type": "array", "items": text(32), "maxItems": rules::report::MAX_ITEMS },
        }),
        &["measure_id", "items"],
    ),
    run_items_update,
    SpaceOf::Object(measure_space)
);

/// The check-ins of `results`, oldest first per key result.
///
/// # Errors
///
/// A database error.
pub async fn check_ins_of(results: &[OkrKeyResult]) -> laravel::Result<BTreeMap<u64, Vec<OkrCheckIn>>> {
    let ids: Vec<u64> = results.iter().map(|result| result.id).collect();
    let mut by_result: BTreeMap<u64, Vec<OkrCheckIn>> = BTreeMap::new();
    if ids.is_empty() {
        return Ok(by_result);
    }
    for check_in in OkrCheckIn::query()
        .filter(OkrCheckIn::key_result_id.is_in(&ids))
        .order_by(OkrCheckIn::id)
        .get()
        .await?
    {
        by_result.entry(check_in.key_result_id).or_default().push(check_in);
    }
    Ok(by_result)
}

/// The work items of `measures` as numbers: total, open and done.
///
/// # Errors
///
/// A database error.
pub async fn item_counts(measures: &[OkrMeasure]) -> laravel::Result<BTreeMap<u64, ItemCounts>> {
    let mut counts: BTreeMap<u64, ItemCounts> = BTreeMap::new();
    let ids: Vec<u64> = measures.iter().map(|measure| measure.id).collect();
    if ids.is_empty() {
        return Ok(counts);
    }
    let links = OkrMeasureItem::query()
        .filter(OkrMeasureItem::measure_id.is_in(&ids))
        .get()
        .await?;
    let items: Vec<u64> = links.iter().map(|link| link.work_item_id).collect();
    let closed: BTreeMap<u64, bool> = WorkItem::query()
        .filter(WorkItem::id.is_in(&items))
        .get()
        .await?
        .into_iter()
        .map(|item| (item.id, item.state == "closed"))
        .collect();
    for link in links {
        let entry = counts.entry(link.measure_id).or_default();
        entry.total += 1;
        if closed.get(&link.work_item_id).copied().unwrap_or_default() {
            entry.done += 1;
        } else {
            entry.open += 1;
        }
    }
    Ok(counts)
}

/// `422` once a key result holds [`rules::report::MAX_CHECK_INS`]
/// check-ins. Run under the organisation lock.
///
/// # Errors
///
/// The refusal, or a database error.
pub async fn room_for_check_in(result_id: u64) -> laravel::Result<()> {
    let count = OkrCheckIn::query()
        .filter(OkrCheckIn::key_result_id.eq(result_id))
        .count()
        .await?;
    checked(rules::room(
        usize::try_from(count).unwrap_or(usize::MAX),
        rules::report::MAX_CHECK_INS,
    ))
}

/// Records a check-in; the caller sets the key result's value reached.
///
/// # Errors
///
/// A database error.
pub async fn record_check_in(result_id: u64, value_milli: i64, note: &str, user: Option<u64>) -> laravel::Result<()> {
    laravel::model::create!(OkrCheckIn {
        key_result_id: result_id,
        value_milli: value_milli,
        note: note.to_owned(),
        created_by: user,
    })
    .await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
struct CheckInInput {
    value: Option<f64>,
    note: Option<String>,
}

fn run_check_in_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let (result, objective) = visible_key_result(&sight, path_id(&call, "key_result_id")?).await?;
        laravel::abort_unless(sight.checks_in(objective.org_unit_id), 403)?;
        let input: CheckInInput = call.input()?;
        let value = checked(rules::milli(input.value.unwrap_or(f64::NAN)))?;
        let note = checked(rules::report::note(input.note.as_deref().unwrap_or_default()))?;
        let user = call.user.id;
        crate::org::locked(async || {
            room_for_check_in(result.id).await?;
            db::transaction(async |_| {
                record_check_in(result.id, value, &note, Some(user)).await?;
                let mut row = OkrKeyResult::find(result.id)
                    .await?
                    .ok_or_else(|| laravel::abort(404))?;
                laravel::model::update!(row {
                    current_milli: Some(value)
                })
                .await
            })
            .await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

fn run_measure_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let (mut measure, objective) = visible_measure(&sight, path_id(&call, "measure_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let input: super::commands::MeasureInput = call.input()?;
        if names(&call.input, "title") {
            measure.title = checked(rules::title(input.title.as_deref().unwrap_or_default()))?;
        }
        if names(&call.input, "description") {
            measure.description = checked(rules::description(input.description.as_deref().unwrap_or_default()))?;
        }
        if names(&call.input, "quarter") {
            measure.quarter = checked(rules::report::quarter(
                input.quarter.as_deref().unwrap_or_default(),
                parse_period(&objective.period)?,
            ))?
            .map(|quarter| quarter.to_string());
        }
        let (unit, period) = (objective.org_unit_id, objective.period.clone());
        db::transaction(async |_| {
            take_back_release(unit, &period).await?;
            let mut row = OkrMeasure::find(measure.id).await?.ok_or_else(|| laravel::abort(404))?;
            laravel::model::update!(row {
                title: measure.title.clone(),
                description: measure.description.clone(),
                quarter: measure.quarter.clone()
            })
            .await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

/// The IDs in `items`, strings only.
fn item_ids(input: Option<&Value>) -> laravel::Result<Vec<String>> {
    let Some(Value::Array(items)) = input else {
        return Err(refused(&OkrError::Items));
    };
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| refused(&OkrError::Items))
        })
        .collect()
}

fn run_items_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let (measure, objective) = visible_measure(&sight, path_id(&call, "measure_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let ids = item_ids(call.input.get("items"))?;
        let numbers = checked(rules::report::item_numbers(&ids, ITEM_PREFIX))?;
        // Unknown and unseen work items are refused alike.
        for number in &numbers {
            visible_item(&call.user, *number)
                .await
                .map_err(|_| refused(&OkrError::Items))?;
        }
        let measure_id = measure.id.cast_signed();
        db::transaction(async |_| {
            db::query!("DELETE FROM okr_measure_items WHERE measure_id = {measure_id}")
                .statement()
                .await?;
            for number in &numbers {
                laravel::model::create!(OkrMeasureItem {
                    measure_id: measure.id,
                    work_item_id: *number,
                })
                .await?;
            }
            Ok(())
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}
