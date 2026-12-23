//! The semantic layer (#411, BI-09, `okf/architecture/bi-platform.md`):
//! one YAML file per gold table in `bi/semantic/`, naming what the LLM and
//! the builder may ask for. It is metadata only: joins, cleaning, history
//! and every derived metric live in the gold SQL of the pipeline; a measure
//! here is one plain aggregate over one column of its own table, written as
//! data (`aggregate`, `column`), never as SQL, so there is nothing to parse
//! and nothing to inject (owner question 2026-12-16 16:27 UTC: no logic in
//! two places).
//!
//! ```yaml
//! model: opac_tickets_per_day
//! dataset: opac_tickets_per_day     # registry key: sources, class, gate
//! table: gold_v2.opac_tickets_per_day
//! description: Tickets des OPAC je Tag
//! time: { column: day, grains: [day, week, month] }
//! dimensions:
//!   state: { column: state, description: Offen oder gelöst }
//! measures:
//!   tickets: { aggregate: sum, column: ticket_count, description: Anzahl Tickets, synonyms: [Tickets] }
//! ```

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use thiserror::Error;

/// Most models of one installation [V].
pub const MAX_MODELS: usize = 500;
/// Most dimensions or measures of one model [V].
pub const MAX_FIELDS: usize = 64;
/// Most synonyms of one field.
pub const MAX_SYNONYMS: usize = 10;
/// Longest description.
pub const MAX_DESCRIPTION: usize = 1000;
/// Longest identifier (Postgres: 63 bytes).
const MAX_IDENT: usize = 63;

/// The gold schemas, one per data class the warehouse of zone N holds.
pub const GOLD_SCHEMAS: [&str; 2] = ["gold_v1", "gold_v2"];

/// How a measure aggregates its column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Aggregate {
    Sum,
    Count,
    CountDistinct,
    Avg,
    Min,
    Max,
}

impl Aggregate {
    /// Every aggregate with its key in the files.
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Sum, "sum"),
        (Self::Count, "count"),
        (Self::CountDistinct, "count_distinct"),
        (Self::Avg, "avg"),
        (Self::Min, "min"),
        (Self::Max, "max"),
    ];

    /// The aggregate named `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, name)| *name == key)
            .map(|(aggregate, _)| *aggregate)
    }

    /// Its key in the files.
    #[must_use]
    pub fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(aggregate, _)| *aggregate == self)
            .map_or("sum", |(_, name)| name)
    }
}

/// A time grain of the time column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grain {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

impl Grain {
    /// Every grain with its key.
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Day, "day"),
        (Self::Week, "week"),
        (Self::Month, "month"),
        (Self::Quarter, "quarter"),
        (Self::Year, "year"),
    ];

    /// The grain named `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, name)| *name == key).map(|(grain, _)| *grain)
    }

    /// Its key, also the unit of Postgres' `date_trunc`.
    #[must_use]
    pub fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(grain, _)| *grain == self)
            .map_or("day", |(_, name)| name)
    }
}

/// The time column of a model and the grains it may be grouped by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Time {
    pub column: String,
    pub grains: BTreeSet<Grain>,
}

/// A dimension: a column to group or filter by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dimension {
    pub column: String,
    pub description: String,
    pub synonyms: Vec<String>,
}

/// A measure: one aggregate over one column (`count` may name none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measure {
    pub aggregate: Aggregate,
    pub column: Option<String>,
    pub description: String,
    pub synonyms: Vec<String>,
}

/// One model of the semantic layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub name: String,
    /// The registry key of its dataset (#370): its sources decide who sees it.
    pub dataset: String,
    /// Schema of the table, one of [`GOLD_SCHEMAS`].
    pub schema: String,
    /// Name of the table.
    pub table: String,
    pub description: String,
    pub time: Option<Time>,
    pub dimensions: BTreeMap<String, Dimension>,
    pub measures: BTreeMap<String, Measure>,
}

/// Why a model file is refused; the message names the place and the rule.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{place}: {rule}")]
pub struct ModelError {
    pub place: String,
    pub rule: String,
}

fn refuse(place: impl Into<String>, rule: impl Into<String>) -> ModelError {
    ModelError {
        place: place.into(),
        rule: rule.into(),
    }
}

/// Whether `text` is a plain identifier: lowercase letters, digits and `_`,
/// starting with a letter, at most 63 characters. Only such names reach SQL.
#[must_use]
pub fn is_ident(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= MAX_IDENT
        && chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

const MODEL_KEYS: [&str; 8] = [
    "model",
    "dataset",
    "table",
    "description",
    "time",
    "dimensions",
    "measures",
    "label",
];
const TIME_KEYS: [&str; 2] = ["column", "grains"];
const DIMENSION_KEYS: [&str; 3] = ["column", "description", "synonyms"];
const MEASURE_KEYS: [&str; 4] = ["aggregate", "column", "description", "synonyms"];

fn object<'a>(value: &'a Value, place: &str, allowed: &[&str]) -> Result<&'a Map<String, Value>, ModelError> {
    let map = value.as_object().ok_or_else(|| refuse(place, "must be a mapping"))?;
    if let Some(unknown) = map.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(refuse(
            format!("{place}.{unknown}"),
            format!("unknown key; allowed: {}", allowed.join(", ")),
        ));
    }
    Ok(map)
}

fn text(map: &Map<String, Value>, key: &str, place: &str) -> Result<String, ModelError> {
    map.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| refuse(format!("{place}.{key}"), "required text"))
}

fn ident(map: &Map<String, Value>, key: &str, place: &str) -> Result<String, ModelError> {
    let value = text(map, key, place)?;
    if is_ident(&value) {
        Ok(value)
    } else {
        Err(refuse(
            format!("{place}.{key}"),
            "lowercase letters, digits and _, starting with a letter, at most 63 characters",
        ))
    }
}

fn description(map: &Map<String, Value>, place: &str) -> Result<String, ModelError> {
    let value = text(map, "description", place)?;
    if value.chars().count() > MAX_DESCRIPTION {
        return Err(refuse(
            format!("{place}.description"),
            format!("at most {MAX_DESCRIPTION} characters"),
        ));
    }
    Ok(value)
}

fn synonyms(map: &Map<String, Value>, place: &str) -> Result<Vec<String>, ModelError> {
    let Some(value) = map.get("synonyms") else {
        return Ok(Vec::new());
    };
    let list = value
        .as_array()
        .ok_or_else(|| refuse(format!("{place}.synonyms"), "must be a list of texts"))?;
    if list.len() > MAX_SYNONYMS {
        return Err(refuse(format!("{place}.synonyms"), format!("at most {MAX_SYNONYMS}")));
    }
    list.iter()
        .map(|entry| {
            entry
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty() && text.chars().count() <= 100)
                .map(str::to_owned)
                .ok_or_else(|| refuse(format!("{place}.synonyms"), "texts of 1 to 100 characters"))
        })
        .collect()
}

fn fields<'a>(map: &'a Map<String, Value>, key: &str, place: &str) -> Result<Vec<(&'a String, &'a Value)>, ModelError> {
    let Some(value) = map.get(key) else {
        return Ok(Vec::new());
    };
    let entries = value
        .as_object()
        .ok_or_else(|| refuse(format!("{place}.{key}"), "must be a mapping of names"))?;
    if entries.len() > MAX_FIELDS {
        return Err(refuse(format!("{place}.{key}"), format!("at most {MAX_FIELDS}")));
    }
    for name in entries.keys() {
        if !is_ident(name) {
            return Err(refuse(
                format!("{place}.{key}.{name}"),
                "a name is lowercase letters, digits and _",
            ));
        }
    }
    Ok(entries.iter().collect())
}

fn time(map: &Map<String, Value>, place: &str) -> Result<Option<Time>, ModelError> {
    let Some(value) = map.get("time") else {
        return Ok(None);
    };
    let place = format!("{place}.time");
    let time = object(value, &place, &TIME_KEYS)?;
    let column = ident(time, "column", &place)?;
    let grains = time
        .get("grains")
        .and_then(Value::as_array)
        .ok_or_else(|| refuse(format!("{place}.grains"), "a list of day, week, month, quarter, year"))?
        .iter()
        .map(|grain| {
            grain
                .as_str()
                .and_then(Grain::parse)
                .ok_or_else(|| refuse(format!("{place}.grains"), "day, week, month, quarter or year"))
        })
        .collect::<Result<BTreeSet<Grain>, ModelError>>()?;
    if grains.is_empty() {
        return Err(refuse(format!("{place}.grains"), "at least one grain"));
    }
    Ok(Some(Time { column, grains }))
}

fn dimensions(map: &Map<String, Value>, file: &str) -> Result<BTreeMap<String, Dimension>, ModelError> {
    let mut all = BTreeMap::new();
    for (key, value) in fields(map, "dimensions", file)? {
        let place = format!("{file}.dimensions.{key}");
        let entry = object(value, &place, &DIMENSION_KEYS)?;
        all.insert(
            key.clone(),
            Dimension {
                column: ident(entry, "column", &place)?,
                description: description(entry, &place)?,
                synonyms: synonyms(entry, &place)?,
            },
        );
    }
    Ok(all)
}

fn measures(map: &Map<String, Value>, file: &str) -> Result<BTreeMap<String, Measure>, ModelError> {
    let mut all = BTreeMap::new();
    for (key, value) in fields(map, "measures", file)? {
        let place = format!("{file}.measures.{key}");
        let entry = object(value, &place, &MEASURE_KEYS)?;
        let aggregate = entry
            .get("aggregate")
            .and_then(Value::as_str)
            .and_then(Aggregate::parse)
            .ok_or_else(|| {
                refuse(
                    format!("{place}.aggregate"),
                    "sum, count, count_distinct, avg, min or max",
                )
            })?;
        let column = match entry.get("column") {
            None if aggregate == Aggregate::Count => None,
            None => {
                return Err(refuse(
                    format!("{place}.column"),
                    "required, only count counts rows without one",
                ));
            }
            Some(_) => Some(ident(entry, "column", &place)?),
        };
        all.insert(
            key.clone(),
            Measure {
                aggregate,
                column,
                description: description(entry, &place)?,
                synonyms: synonyms(entry, &place)?,
            },
        );
    }
    Ok(all)
}

/// Reads one model file.
///
/// # Errors
///
/// No YAML, not one document, or the first rule the model breaks.
pub fn parse(file: &str, source: &str) -> Result<Model, ModelError> {
    let documents = ulb_bundle_software_catalog::yaml::load(source).map_err(|error| refuse(file, error.to_string()))?;
    let [document] = documents.as_slice() else {
        return Err(refuse(file, "one YAML document per model"));
    };
    let map = object(document, file, &MODEL_KEYS)?;
    let name = ident(map, "model", file)?;
    let dataset = ident(map, "dataset", file)?;
    let qualified = text(map, "table", file)?;
    let (schema, table) = qualified
        .split_once('.')
        .filter(|(schema, table)| GOLD_SCHEMAS.contains(schema) && is_ident(table))
        .ok_or_else(|| {
            refuse(
                format!("{file}.table"),
                "gold_v1.<table> or gold_v2.<table>; BI reads gold only",
            )
        })?;
    let mut model = Model {
        name,
        dataset,
        schema: schema.to_owned(),
        table: table.to_owned(),
        description: description(map, file)?,
        time: time(map, file)?,
        dimensions: BTreeMap::new(),
        measures: BTreeMap::new(),
    };
    model.dimensions = dimensions(map, file)?;
    model.measures = measures(map, file)?;
    if model.measures.is_empty() {
        return Err(refuse(format!("{file}.measures"), "at least one measure"));
    }
    if let Some(clash) = model.dimensions.keys().find(|name| model.measures.contains_key(*name)) {
        return Err(refuse(
            format!("{file}.{clash}"),
            "a name is a dimension or a measure, not both",
        ));
    }
    if model.dimensions.contains_key("time") || model.measures.contains_key("time") {
        return Err(refuse(file, "`time` names the time column; no field may be called so"));
    }
    Ok(model)
}

/// A gold table as the pipeline declares it: the class of its schema
/// follows from its sources there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldTable {
    pub schema: String,
    pub table: String,
}

/// Problems of a whole layer: names twice, a dataset twice, a table no
/// pipeline declares (when `tables` is given), too many models.
#[must_use]
pub fn layer_problems(models: &[Model], tables: Option<&[GoldTable]>) -> Vec<String> {
    let mut problems = Vec::new();
    if models.len() > MAX_MODELS {
        problems.push(format!("at most {MAX_MODELS} models"));
    }
    let mut names = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for model in models {
        if !names.insert(model.name.as_str()) {
            problems.push(format!("model `{}` is defined twice", model.name));
        }
        if !targets.insert((model.schema.as_str(), model.table.as_str())) {
            problems.push(format!("table {}.{} has two models", model.schema, model.table));
        }
        if let Some(tables) = tables
            && !tables
                .iter()
                .any(|table| table.schema == model.schema && table.table == model.table)
        {
            problems.push(format!(
                "model `{}`: no pipeline declares {}.{} (or it lives in another class's schema)",
                model.name, model.schema, model.table
            ));
        }
    }
    problems
}

#[cfg(test)]
#[path = "semantic_tests.rs"]
mod tests;
