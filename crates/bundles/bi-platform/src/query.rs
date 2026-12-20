//! The query compiler (#412, BI-09, `okf/architecture/bi-platform.md`): a
//! tile query of the dashboard spec (`ulb-dashboard/1`) names a model of
//! the semantic layer, measures, dimensions, a time grain and range,
//! filters and a limit. It is checked against the model and compiled to one
//! SQL statement whose identifiers come only from the model (plain
//! identifiers, quoted) and whose values are only bound parameters, all
//! text (cast in SQL). Nothing of the input is copied into the SQL text.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};
use thiserror::Error;

use crate::semantic::{Grain, Model};

/// Most rows of one tile.
pub const MAX_ROWS: u32 = 5000;
/// Most values of one filter.
pub const MAX_VALUES: usize = 100;
/// Most filters of one query.
pub const MAX_FILTERS: usize = 20;
/// Longest filter value.
pub const MAX_VALUE: usize = 200;
/// The statement timeout of a tile query, in milliseconds.
pub const TIMEOUT_MS: u32 = 20_000;

/// A relative time range, counted back from today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Days(u16),
    All,
}

impl Range {
    /// The ranges a spec may name.
    pub const ALL: [(&'static str, Self); 6] = [
        ("last_7_days", Self::Days(7)),
        ("last_30_days", Self::Days(30)),
        ("last_90_days", Self::Days(90)),
        ("last_365_days", Self::Days(365)),
        ("last_730_days", Self::Days(730)),
        ("all", Self::All),
    ];

    /// The range named `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().find(|(name, _)| *name == key).map(|(_, range)| *range)
    }
}

/// How a filter compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    In,
    NotIn,
}

/// One filter on a dimension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub dimension: String,
    pub op: Op,
    pub values: Vec<String>,
}

/// A checked tile query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileQuery {
    pub model: String,
    pub measures: Vec<String>,
    pub dimensions: Vec<String>,
    pub grain: Option<Grain>,
    pub range: Range,
    pub filters: Vec<Filter>,
    pub limit: u32,
}

/// Why a query is refused: the path in the input and what to do, so a
/// person or a model can repair it.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{path}: {rule}")]
pub struct QueryError {
    pub path: String,
    pub rule: String,
}

fn refuse(path: impl Into<String>, rule: impl Into<String>) -> QueryError {
    QueryError {
        path: path.into(),
        rule: rule.into(),
    }
}

fn names(
    input: &Map<String, Value>,
    key: &str,
    allowed: &BTreeSet<&str>,
    kind: &str,
) -> Result<Vec<String>, QueryError> {
    let Some(value) = input.get(key) else {
        return Ok(Vec::new());
    };
    let list = value.as_array().ok_or_else(|| refuse(key, "a list of names"))?;
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (index, entry) in list.iter().enumerate() {
        let name = entry.as_str().unwrap_or_default();
        if !allowed.contains(name) {
            let offered: Vec<&str> = allowed.iter().copied().collect();
            return Err(refuse(
                format!("{key}[{index}]"),
                format!("no {kind} `{name}` in this model; it offers: {}", offered.join(", ")),
            ));
        }
        if !seen.insert(name) {
            return Err(refuse(format!("{key}[{index}]"), format!("`{name}` is named twice")));
        }
        out.push(name.to_owned());
    }
    Ok(out)
}

fn values(list: Option<&Value>, path: &str) -> Result<Vec<String>, QueryError> {
    list.and_then(Value::as_array)
        .filter(|values| !values.is_empty() && values.len() <= MAX_VALUES)
        .ok_or_else(|| refuse(path, format!("1 to {MAX_VALUES} values")))?
        .iter()
        .map(|value| match value {
            Value::String(text) if text.chars().count() <= MAX_VALUE && !text.chars().any(char::is_control) => {
                Ok(text.clone())
            }
            Value::Number(number) => Ok(number.to_string()),
            _ => Err(refuse(
                path,
                format!("texts without control characters or numbers, at most {MAX_VALUE} characters"),
            )),
        })
        .collect()
}

fn filters(input: &Map<String, Value>, dimensions: &BTreeSet<&str>) -> Result<Vec<Filter>, QueryError> {
    let Some(value) = input.get("where") else {
        return Ok(Vec::new());
    };
    let list = value.as_array().ok_or_else(|| refuse("where", "a list of filters"))?;
    if list.len() > MAX_FILTERS {
        return Err(refuse("where", format!("at most {MAX_FILTERS} filters")));
    }
    list.iter()
        .enumerate()
        .map(|(index, entry)| {
            let path = format!("where[{index}]");
            let entry = entry.as_object().ok_or_else(|| refuse(&path, "a filter object"))?;
            if let Some(unknown) = entry
                .keys()
                .find(|key| !["dimension", "op", "values"].contains(&key.as_str()))
            {
                return Err(refuse(
                    format!("{path}.{unknown}"),
                    "unknown key; a filter has dimension, op, values",
                ));
            }
            let dimension = entry.get("dimension").and_then(Value::as_str).unwrap_or_default();
            if !dimensions.contains(dimension) {
                return Err(refuse(
                    format!("{path}.dimension"),
                    format!("no dimension `{dimension}` in this model"),
                ));
            }
            let op = match entry.get("op").and_then(Value::as_str) {
                Some("in") => Op::In,
                Some("not_in") => Op::NotIn,
                _ => return Err(refuse(format!("{path}.op"), "in or not_in")),
            };
            let values = values(entry.get("values"), &format!("{path}.values"))?;
            Ok(Filter {
                dimension: dimension.to_owned(),
                op,
                values,
            })
        })
        .collect()
}

const QUERY_KEYS: [&str; 6] = ["model", "measures", "dimensions", "time", "where", "limit"];

/// Checks the `query` block of a tile against `model`.
///
/// # Errors
///
/// The first rule the input breaks, with its path.
pub fn check(model: &Model, input: &Map<String, Value>) -> Result<TileQuery, QueryError> {
    if let Some(unknown) = input.keys().find(|key| !QUERY_KEYS.contains(&key.as_str())) {
        return Err(refuse(
            unknown.as_str(),
            format!("unknown key; a query has {}", QUERY_KEYS.join(", ")),
        ));
    }
    if input.get("model").and_then(Value::as_str) != Some(model.name.as_str()) {
        return Err(refuse("model", format!("must be `{}`", model.name)));
    }
    let measure_names: BTreeSet<&str> = model.measures.keys().map(String::as_str).collect();
    let dimension_names: BTreeSet<&str> = model.dimensions.keys().map(String::as_str).collect();
    let measures = names(input, "measures", &measure_names, "measure")?;
    if measures.is_empty() {
        return Err(refuse("measures", "at least one measure"));
    }
    let dimensions = names(input, "dimensions", &dimension_names, "dimension")?;
    let (grain, range) = time(model, input.get("time"))?;
    let limit = match input.get("limit") {
        None => MAX_ROWS,
        Some(value) => value
            .as_u64()
            .and_then(|limit| u32::try_from(limit).ok())
            .filter(|limit| (1..=MAX_ROWS).contains(limit))
            .ok_or_else(|| refuse("limit", format!("1 to {MAX_ROWS}")))?,
    };
    Ok(TileQuery {
        model: model.name.clone(),
        measures,
        dimensions,
        grain,
        range,
        filters: filters(input, &dimension_names)?,
        limit,
    })
}

fn time(model: &Model, value: Option<&Value>) -> Result<(Option<Grain>, Range), QueryError> {
    let Some(value) = value else {
        return Ok((None, Range::All));
    };
    let time = value
        .as_object()
        .ok_or_else(|| refuse("time", "an object with grain and range"))?;
    let Some(column) = &model.time else {
        return Err(refuse("time", "this model has no time column"));
    };
    let grain = match time.get("grain") {
        None => None,
        Some(grain) => {
            let grain = grain
                .as_str()
                .and_then(Grain::parse)
                .filter(|grain| column.grains.contains(grain));
            let offered: Vec<&str> = column.grains.iter().map(|grain| grain.key()).collect();
            Some(grain.ok_or_else(|| refuse("time.grain", format!("one of {}", offered.join(", "))))?)
        }
    };
    let range = match time.get("range") {
        None => Range::All,
        Some(range) => range.as_str().and_then(Range::parse).ok_or_else(|| {
            let offered: Vec<&str> = Range::ALL.iter().map(|(name, _)| *name).collect();
            refuse("time.range", format!("one of {}", offered.join(", ")))
        })?,
    };
    Ok((grain, range))
}

/// The JSON Schema of a tile query, part of the spec's schema and the
/// input of `bi_platform.query`.
#[must_use]
pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "model": { "type": "string", "description": "A model of bi_platform.models.index" },
            "measures": {
                "type": "array", "minItems": 1, "items": { "type": "string" },
                "description": "Measures of the model; each is aggregated as the model says"
            },
            "dimensions": { "type": "array", "items": { "type": "string" }, "description": "Dimensions to group by" },
            "time": {
                "type": "object",
                "properties": {
                    "grain": { "type": "string", "description": "A time grain of the model, such as week" },
                    "range": {
                        "type": "string",
                        "enum": Range::ALL.iter().map(|(name, _)| *name).collect::<Vec<_>>()
                    }
                },
                "additionalProperties": false
            },
            "where": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "dimension": { "type": "string" },
                        "op": { "type": "string", "enum": ["in", "not_in"] },
                        "values": { "type": "array", "minItems": 1, "items": { "type": "string" } }
                    },
                    "required": ["dimension", "op", "values"],
                    "additionalProperties": false
                }
            },
            "limit": { "type": "integer", "minimum": 1, "maximum": MAX_ROWS }
        },
        "required": ["model", "measures"],
        "additionalProperties": false,
    })
}

/// A compiled query: SQL with `$n` placeholders and its text parameters.
/// The statement returns one value, the rows as a JSON array of objects in
/// the order of the columns: `time` first when grouped by time, then the
/// dimensions, then the measures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compiled {
    pub sql: String,
    pub params: Vec<String>,
}

fn quote(ident: &str) -> String {
    // Identifiers are checked plain names (`semantic::is_ident`); quoting
    // only keeps reserved words working.
    format!("\"{ident}\"")
}

fn measure_sql(measure: &crate::semantic::Measure) -> String {
    match (measure.aggregate.key(), measure.column.as_deref().map(quote)) {
        ("count", None) => "count(*)".to_owned(),
        ("count_distinct", Some(column)) => format!("count(DISTINCT {column})"),
        (aggregate, Some(column)) => format!("{aggregate}({column})"),
        (aggregate, None) => format!("{aggregate}(*)"),
    }
}

/// The `SELECT` list and the `GROUP BY` names of `query`.
fn columns(model: &Model, query: &TileQuery) -> (Vec<String>, Vec<String>) {
    let mut select = Vec::new();
    let mut group = Vec::new();
    if let (Some(grain), Some(time)) = (query.grain, &model.time) {
        select.push(format!(
            "date_trunc('{}', {})::date AS \"time\"",
            grain.key(),
            quote(&time.column)
        ));
        group.push("\"time\"".to_owned());
    }
    for name in &query.dimensions {
        select.push(format!("{} AS {}", quote(&model.dimensions[name].column), quote(name)));
        group.push(quote(name));
    }
    for name in &query.measures {
        select.push(format!("{} AS {}", measure_sql(&model.measures[name]), quote(name)));
    }
    (select, group)
}

/// The `WHERE` conditions of `query`, their values pushed to `params`.
fn conditions(model: &Model, query: &TileQuery, today: &str, params: &mut Vec<String>) -> Vec<String> {
    let mut conditions = Vec::new();
    if let (Range::Days(days), Some(time)) = (query.range, &model.time) {
        params.push(today.to_owned());
        params.push(days.to_string());
        conditions.push(format!(
            "{} > CAST(${} AS date) - CAST(${} AS integer)",
            quote(&time.column),
            params.len() - 1,
            params.len()
        ));
    }
    for filter in &query.filters {
        let mut placeholders = Vec::new();
        for value in &filter.values {
            params.push(value.clone());
            placeholders.push(format!("${}", params.len()));
        }
        let op = match filter.op {
            Op::In => "IN",
            Op::NotIn => "NOT IN",
        };
        conditions.push(format!(
            "CAST({} AS text) {op} ({})",
            quote(&model.dimensions[&filter.dimension].column),
            placeholders.join(", ")
        ));
    }
    conditions
}

/// Compiles `query` for `model`; `today` (`YYYY-MM-DD`) anchors the range.
#[must_use]
pub fn compile(model: &Model, query: &TileQuery, today: &str) -> Compiled {
    compile_with_minimum(model, query, today, None)
}

/// Compiles `query` as [`compile`]; with `min_rows` every group (or the
/// whole result without a grouping) that holds fewer rows is left out
/// (CLS-01.4: a person cleared only for the KPI class gets aggregates of at
/// least that many rows).
#[must_use]
pub fn compile_with_minimum(model: &Model, query: &TileQuery, today: &str, min_rows: Option<u64>) -> Compiled {
    let mut params: Vec<String> = Vec::new();
    let (select, group) = columns(model, query);
    let conditions = conditions(model, query, today, &mut params);
    let mut sql = format!(
        "SELECT {} FROM {}.{}",
        select.join(", "),
        quote(&model.schema),
        quote(&model.table)
    );
    if !conditions.is_empty() {
        sql = format!("{sql} WHERE {}", conditions.join(" AND "));
    }
    let having = min_rows.map_or_else(String::new, |least| format!(" HAVING COUNT(*) >= {least}"));
    if group.is_empty() {
        sql.push_str(&having);
    } else {
        let names = group.join(", ");
        sql = format!("{sql} GROUP BY {names}{having} ORDER BY {names}");
    }
    Compiled {
        sql: format!(
            "SELECT coalesce(json_agg(q), '[]'::json)::text FROM ({sql} LIMIT {}) q",
            query.limit
        ),
        params,
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
