//! The commands of the bundle `strategy-okr`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`). Objectives belong to
//! units, not spaces: every command runs under the instance switch, and a
//! path id that names nothing the caller sees answers `404` before it.

use laravel::db;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use ulb_bundle_strategy_okr::{self as rules, OkrError, Period};

use super::{
    KEY, OkrKeyResult, OkrMeasure, OkrObjective, Sight, check_contribution, check_release, objective_view,
    objectives_of, overview, refused, take_back_release, this_year, visible_objective,
};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

pub(super) fn schema(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

pub(super) fn id() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

pub(super) fn text(max: usize) -> Value {
    json!({ "type": "string", "maxLength": max })
}

fn period() -> Value {
    json!({ "type": "string", "pattern": "^[0-9]{4}(-(H[12]|Q[1-4]))?$", "description": "2027, 2027-H1 or 2027-Q3" })
}

pub(super) fn number() -> Value {
    json!({ "type": "number" })
}

macro_rules! okr_command {
    ($name:literal, $method:expr, $path:literal, $status:literal, $description:literal, $schema:expr, $run:ident, $space:expr) => {
        inventory::submit! {
            Command {
                bundle: KEY, name: $name, method: $method, path: $path, status: $status,
                description: $description, input_schema: || $schema, run: $run,
            }
        }
        inventory::submit! { CommandSpace { command: $name, space: $space } }
    };
}
pub(super) use okr_command;

okr_command!(
    "strategy_okr.index",
    Method::Get,
    "/api/okr",
    200,
    "The OKR of every unit you see for one period (`period`: 2027, 2027-H1 or 2027-Q3; default the current \
        year): per unit its objectives with key results (baseline, target, current, progress in percent), \
        measures, the objective each contributes to, and the release state (strategy, pending, released).",
    schema(json!({ "period": period() }), &[]),
    run_index,
    SpaceOf::Instance
);

inventory::submit! {
    ShowsNoPersons {
        command: "strategy_okr.index",
        reason: "the plans of units: objectives, numbers, measures and the release day, never a person",
    }
}

okr_command!(
    "strategy_okr.objectives.store",
    Method::Post,
    "/api/okr/objectives",
    201,
    "Adds an objective to a unit for a period (`unit_id`, `period`, `title` 1 to 200 characters, optional \
        `description` and `contributes_to`: an objective of a unit above in a period containing this one). At \
        most 12 per unit and period. Needs strategy_okr.write on the unit; takes back the unit's release.",
    schema(
        json!({
            "unit_id": id(), "period": period(), "title": text(rules::MAX_TITLE_CHARS),
            "description": text(rules::MAX_DESCRIPTION_CHARS), "contributes_to": { "type": ["integer", "null"], "minimum": 1 },
        }),
        &["unit_id", "period", "title"],
    ),
    run_objective_store,
    SpaceOf::Object(unit_space)
);

okr_command!(
    "strategy_okr.objectives.update",
    Method::Patch,
    "/api/okr/objectives/{objective_id}",
    200,
    "Changes an objective's `title`, `description` or `contributes_to` (null: none). Needs strategy_okr.write \
        on its unit; takes back the unit's release.",
    schema(
        json!({
            "objective_id": id(), "title": text(rules::MAX_TITLE_CHARS),
            "description": text(rules::MAX_DESCRIPTION_CHARS), "contributes_to": { "type": ["integer", "null"], "minimum": 1 },
        }),
        &["objective_id"],
    ),
    run_objective_update,
    SpaceOf::Object(objective_space)
);

okr_command!(
    "strategy_okr.objectives.destroy",
    Method::Delete,
    "/api/okr/objectives/{objective_id}",
    200,
    "Deletes an objective with its key results and measures; objectives that contributed to it stand on their \
        own. Needs strategy_okr.write on its unit; takes back the unit's release.",
    schema(json!({ "objective_id": id() }), &["objective_id"]),
    run_objective_destroy,
    SpaceOf::Object(objective_space)
);

okr_command!(
    "strategy_okr.key_results.store",
    Method::Post,
    "/api/okr/objectives/{objective_id}/key-results",
    201,
    "Adds a key result to an objective (`title`, optional `unit` such as % or Anzahl, `baseline` and `target`, \
        which must differ). At most 8 per objective. Needs strategy_okr.write on its unit; takes back the release.",
    schema(
        json!({
            "objective_id": id(), "title": text(rules::MAX_TITLE_CHARS), "unit": text(40),
            "baseline": number(), "target": number(),
        }),
        &["objective_id", "title", "baseline", "target"],
    ),
    run_key_result_store,
    SpaceOf::Object(objective_space)
);

okr_command!(
    "strategy_okr.key_results.update",
    Method::Patch,
    "/api/okr/key-results/{key_result_id}",
    200,
    "Changes a key result: `title`, `unit`, `baseline`, `target` (a change of the plan: takes back the \
        release) or `current`, the value reached (a check-in: the release stays; null clears it). Needs \
        strategy_okr.write on its unit.",
    schema(
        json!({
            "key_result_id": id(), "title": text(rules::MAX_TITLE_CHARS), "unit": text(40),
            "baseline": number(), "target": number(), "current": { "type": ["number", "null"] },
        }),
        &["key_result_id"],
    ),
    run_key_result_update,
    SpaceOf::Object(key_result_space)
);

okr_command!(
    "strategy_okr.key_results.destroy",
    Method::Delete,
    "/api/okr/key-results/{key_result_id}",
    200,
    "Deletes a key result. Needs strategy_okr.write on its unit; takes back the unit's release.",
    schema(json!({ "key_result_id": id() }), &["key_result_id"]),
    run_key_result_destroy,
    SpaceOf::Object(key_result_space)
);

okr_command!(
    "strategy_okr.measures.store",
    Method::Post,
    "/api/okr/objectives/{objective_id}/measures",
    201,
    "Adds a measure below an objective (`title`, optional `description` and `quarter`, the quarter it is \
        planned for inside the objective's period, such as 2027-Q2). At most 30 per objective. Needs \
        strategy_okr.write on its unit; takes back the release.",
    schema(
        json!({
            "objective_id": id(), "title": text(rules::MAX_TITLE_CHARS),
            "description": text(rules::MAX_DESCRIPTION_CHARS), "quarter": text(16),
        }),
        &["objective_id", "title"],
    ),
    run_measure_store,
    SpaceOf::Object(objective_space)
);

okr_command!(
    "strategy_okr.measures.destroy",
    Method::Delete,
    "/api/okr/measures/{measure_id}",
    200,
    "Deletes a measure. Needs strategy_okr.write on its unit; takes back the unit's release.",
    schema(json!({ "measure_id": id() }), &["measure_id"]),
    run_measure_destroy,
    SpaceOf::Object(measure_space)
);

okr_command!(
    "strategy_okr.releases.store",
    Method::Post,
    "/api/okr/releases",
    201,
    "Releases the OKR of a unit for a period (`unit_id`, `period`; STR-06). Only a holder of \
        strategy_okr.release on the unit directly above who wrote nothing of it; the top unit's strategy needs \
        none (422). Any later change of the plan takes the release back.",
    schema(json!({ "unit_id": id(), "period": period() }), &["unit_id", "period"]),
    run_release_store,
    SpaceOf::Object(unit_space)
);

/// The id in the path field `name`.
pub(super) fn path_id(call: &Call, name: &str) -> laravel::Result<u64> {
    call.input
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| laravel::abort(404))
}

/// A unit lies in no space; one the caller does not see answers `404`
/// before the switch check.
fn unit_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        laravel::abort_unless(sight.sees(path_id(call, "unit_id")?), 404)?;
        Ok(None)
    })
}

/// An objective lies in no space; one the caller does not see answers
/// `404` before the switch check.
fn objective_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        visible_objective(&sight, path_id(call, "objective_id")?).await?;
        Ok(None)
    })
}

pub(super) async fn visible_key_result(sight: &Sight, id: u64) -> laravel::Result<(OkrKeyResult, OkrObjective)> {
    let result = OkrKeyResult::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    let objective = visible_objective(sight, result.objective_id).await?;
    Ok((result, objective))
}

pub(super) fn key_result_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        visible_key_result(&sight, path_id(call, "key_result_id")?).await?;
        Ok(None)
    })
}

pub(super) async fn visible_measure(sight: &Sight, id: u64) -> laravel::Result<(OkrMeasure, OkrObjective)> {
    let measure = OkrMeasure::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    let objective = visible_objective(sight, measure.objective_id).await?;
    Ok((measure, objective))
}

pub(super) fn measure_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        visible_measure(&sight, path_id(call, "measure_id")?).await?;
        Ok(None)
    })
}

pub(super) fn parse_period(text: &str) -> laravel::Result<Period> {
    Period::parse(text).map_err(|error| refused(&error))
}

pub(super) fn checked<T>(result: Result<T, OkrError>) -> laravel::Result<T> {
    result.map_err(|error| refused(&error))
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move {
        // A query value of digits (`2027`) arrives as a number.
        let period = match call.input.get("period") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Number(number)) => number.to_string(),
            _ => this_year(),
        };
        to_json(overview(call.user.id, &period).await?)
    })
}

#[derive(Debug, Deserialize)]
struct ObjectiveInput {
    unit_id: u64,
    period: String,
    title: Option<String>,
    description: Option<String>,
    contributes_to: Option<u64>,
}

fn run_objective_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ObjectiveInput = call.input()?;
        let sight = Sight::of(call.user.id).await?;
        sight.require_write(input.unit_id)?;
        let period = parse_period(&input.period)?;
        let title = checked(rules::title(input.title.as_deref().unwrap_or_default()))?;
        let description = checked(rules::description(input.description.as_deref().unwrap_or_default()))?;
        if let Some(target) = input.contributes_to {
            check_contribution(&sight, input.unit_id, period, target).await?;
        }
        let key = period.to_string();
        let user = call.user.id;
        let unit = input.unit_id;
        let objective = crate::org::locked(async || {
            checked(rules::room(
                objectives_of(unit, &key).await?.len(),
                rules::MAX_OBJECTIVES,
            ))?;
            db::transaction(async |_| {
                take_back_release(unit, &key).await?;
                laravel::model::create!(OkrObjective {
                    org_unit_id: unit,
                    period: key.clone(),
                    title: title.clone(),
                    description: description.clone(),
                    contributes_to: input.contributes_to,
                    created_by: Some(user),
                    updated_by: Some(user),
                })
                .await
            })
            .await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

/// Whether the input names `field` (a `null` counts: it clears).
pub(super) fn names(input: &Map<String, Value>, field: &str) -> bool {
    input.contains_key(field)
}

#[derive(Debug, Deserialize)]
struct ObjectiveUpdate {
    title: Option<String>,
    description: Option<String>,
    contributes_to: Option<u64>,
}

fn run_objective_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let mut objective = visible_objective(&sight, path_id(&call, "objective_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let input: ObjectiveUpdate = call.input()?;
        if names(&call.input, "title") {
            objective.title = checked(rules::title(input.title.as_deref().unwrap_or_default()))?;
        }
        if names(&call.input, "description") {
            objective.description = checked(rules::description(input.description.as_deref().unwrap_or_default()))?;
        }
        if names(&call.input, "contributes_to") {
            if let Some(target) = input.contributes_to {
                check_contribution(&sight, objective.org_unit_id, parse_period(&objective.period)?, target).await?;
            }
            objective.contributes_to = input.contributes_to;
        }
        objective.updated_by = Some(call.user.id);
        let (unit, period) = (objective.org_unit_id, objective.period.clone());
        let objective = db::transaction(async |_| {
            take_back_release(unit, &period).await?;
            let mut row = OkrObjective::find(objective.id)
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            laravel::model::update!(row {
                title: objective.title.clone(),
                description: objective.description.clone(),
                contributes_to: objective.contributes_to,
                updated_by: objective.updated_by
            })
            .await?;
            Ok(row)
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

fn run_objective_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let objective = visible_objective(&sight, path_id(&call, "objective_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let id = objective.id;
        db::transaction(async |_| {
            take_back_release(objective.org_unit_id, &objective.period).await?;
            objective.clone().delete().await
        })
        .await?;
        Ok(json!({ "deleted": super::reference(id) }))
    })
}

#[derive(Debug, Deserialize)]
struct KeyResultInput {
    title: Option<String>,
    unit: Option<String>,
    baseline: Option<f64>,
    target: Option<f64>,
    current: Option<f64>,
}

fn unit_text(unit: Option<&str>) -> laravel::Result<String> {
    let unit = unit.unwrap_or_default().trim();
    if unit.chars().count() > 40 || unit.chars().any(char::is_control) {
        return Err(laravel::abort_with(422, "Einheit mit höchstens 40 Zeichen angeben."));
    }
    Ok(unit.to_owned())
}

fn run_key_result_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let objective = visible_objective(&sight, path_id(&call, "objective_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let input: KeyResultInput = call.input()?;
        let title = checked(rules::title(input.title.as_deref().unwrap_or_default()))?;
        let unit = unit_text(input.unit.as_deref())?;
        let (baseline, target) = (input.baseline.unwrap_or(f64::NAN), input.target.unwrap_or(f64::NAN));
        checked(rules::values(baseline, target))?;
        let (baseline, target) = (checked(rules::milli(baseline))?, checked(rules::milli(target))?);
        checked(rules::values(rules::from_milli(baseline), rules::from_milli(target)))?;
        let user = call.user.id;
        let owner = objective.clone();
        crate::org::locked(async || {
            let count = OkrKeyResult::query()
                .filter(OkrKeyResult::objective_id.eq(owner.id))
                .count()
                .await?;
            checked(rules::room(
                usize::try_from(count).unwrap_or(usize::MAX),
                rules::MAX_KEY_RESULTS,
            ))?;
            db::transaction(async |_| {
                take_back_release(owner.org_unit_id, &owner.period).await?;
                laravel::model::create!(OkrKeyResult {
                    objective_id: owner.id,
                    title: title.clone(),
                    unit: unit.clone(),
                    baseline_milli: baseline,
                    target_milli: target,
                    current_milli: None,
                    created_by: Some(user),
                    updated_by: Some(user),
                })
                .await
            })
            .await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

fn run_key_result_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let (mut result, objective) = visible_key_result(&sight, path_id(&call, "key_result_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let input: KeyResultInput = call.input()?;
        let mut plan_changed = false;
        if names(&call.input, "title") {
            result.title = checked(rules::title(input.title.as_deref().unwrap_or_default()))?;
            plan_changed = true;
        }
        if names(&call.input, "unit") {
            result.unit = unit_text(input.unit.as_deref())?;
            plan_changed = true;
        }
        for (field, value, slot) in [
            ("baseline", input.baseline, &mut result.baseline_milli),
            ("target", input.target, &mut result.target_milli),
        ] {
            if names(&call.input, field) {
                *slot = checked(rules::milli(value.unwrap_or(f64::NAN)))?;
                plan_changed = true;
            }
        }
        checked(rules::values(
            rules::from_milli(result.baseline_milli),
            rules::from_milli(result.target_milli),
        ))?;
        if names(&call.input, "current") {
            result.current_milli = input
                .current
                .map(rules::milli)
                .transpose()
                .map_err(|error| refused(&error))?;
        }
        result.updated_by = Some(call.user.id);
        let unit = objective.org_unit_id;
        let period = objective.period.clone();
        let check_in = if names(&call.input, "current") {
            result.current_milli
        } else {
            None
        };
        let user = call.user.id;
        crate::org::locked(async || {
            if check_in.is_some() {
                super::report::room_for_check_in(result.id).await?;
            }
            db::transaction(async |_| {
                if plan_changed {
                    take_back_release(unit, &period).await?;
                }
                if let Some(value) = check_in {
                    super::report::record_check_in(result.id, value, "", Some(user)).await?;
                }
                let mut row = OkrKeyResult::find(result.id)
                    .await?
                    .ok_or_else(|| laravel::abort(404))?;
                laravel::model::update!(row {
                    title: result.title.clone(),
                    unit: result.unit.clone(),
                    baseline_milli: result.baseline_milli,
                    target_milli: result.target_milli,
                    current_milli: result.current_milli,
                    updated_by: result.updated_by
                })
                .await
            })
            .await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

fn run_key_result_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let (result, objective) = visible_key_result(&sight, path_id(&call, "key_result_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let unit = objective.org_unit_id;
        let period = objective.period.clone();
        db::transaction(async |_| {
            take_back_release(unit, &period).await?;
            result.clone().delete().await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

#[derive(Debug, Deserialize)]
pub(super) struct MeasureInput {
    pub(super) title: Option<String>,
    pub(super) description: Option<String>,
    pub(super) quarter: Option<String>,
}

fn run_measure_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let objective = visible_objective(&sight, path_id(&call, "objective_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let input: MeasureInput = call.input()?;
        let title = checked(rules::title(input.title.as_deref().unwrap_or_default()))?;
        let description = checked(rules::description(input.description.as_deref().unwrap_or_default()))?;
        let quarter = checked(rules::report::quarter(
            input.quarter.as_deref().unwrap_or_default(),
            parse_period(&objective.period)?,
        ))?
        .map(|quarter| quarter.to_string());
        let user = call.user.id;
        let owner = objective.clone();
        crate::org::locked(async || {
            let count = OkrMeasure::query()
                .filter(OkrMeasure::objective_id.eq(owner.id))
                .count()
                .await?;
            checked(rules::room(
                usize::try_from(count).unwrap_or(usize::MAX),
                rules::MAX_MEASURES,
            ))?;
            db::transaction(async |_| {
                take_back_release(owner.org_unit_id, &owner.period).await?;
                laravel::model::create!(OkrMeasure {
                    objective_id: owner.id,
                    title: title.clone(),
                    description: description.clone(),
                    quarter: quarter.clone(),
                    created_by: Some(user),
                })
                .await
            })
            .await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

fn run_measure_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let sight = Sight::of(call.user.id).await?;
        let (measure, objective) = visible_measure(&sight, path_id(&call, "measure_id")?).await?;
        sight.require_write(objective.org_unit_id)?;
        let unit = objective.org_unit_id;
        let period = objective.period.clone();
        db::transaction(async |_| {
            take_back_release(unit, &period).await?;
            measure.clone().delete().await
        })
        .await?;
        to_json(objective_view(&sight, objective).await?)
    })
}

#[derive(Debug, Deserialize)]
struct ReleaseInput {
    unit_id: u64,
    period: String,
}

fn run_release_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ReleaseInput = call.input()?;
        let sight = Sight::of(call.user.id).await?;
        laravel::abort_unless(sight.sees(input.unit_id), 404)?;
        let key = parse_period(&input.period)?.to_string();
        let user = call.user.id;
        let unit = input.unit_id;
        crate::org::locked(async || {
            check_release(&sight, user, unit, &key).await?;
            let (stored_unit, now) = (unit.cast_signed(), laravel::now().timestamp());
            let stored_user = user.cast_signed();
            db::query!(
                "INSERT INTO okr_releases (org_unit_id, period, released_by, created_at, updated_at)
                 VALUES ({stored_unit}, {key}, {stored_user}, {now}, {now})
                 ON CONFLICT (org_unit_id, period) DO NOTHING"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await?;
        Ok(json!({ "unit_id": unit, "period": key, "state": "released" }))
    })
}
