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

/// The `SELECT` list of `query` and the positions in it to group and order
/// by. Positions, since a name would mean a column of the table first
/// where the table has one of that name, and then not the group the
/// answer shows.
fn columns(model: &Model, query: &TileQuery) -> (Vec<String>, Vec<String>) {
    let mut select = Vec::new();
    let mut group = Vec::new();
    if let (Some(grain), Some(time)) = (query.grain, &model.time) {
        select.push(format!(
            "date_trunc('{}', {})::date AS \"time\"",
            grain.key(),
            quote(&time.column)
        ));
        group.push(select.len().to_string());
    }
    for name in &query.dimensions {
        select.push(format!("{} AS {}", quote(&model.dimensions[name].column), quote(name)));
        group.push(select.len().to_string());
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

/// The statement of `query` without the wrapping of the answer.
fn statement(model: &Model, query: &TileQuery, today: &str, params: &mut Vec<String>) -> String {
    let (select, group) = columns(model, query);
    let conditions = conditions(model, query, today, params);
    let mut sql = format!(
        "SELECT {} FROM {}.{}",
        select.join(", "),
        quote(&model.schema),
        quote(&model.table)
    );
    if !conditions.is_empty() {
        sql = format!("{sql} WHERE {}", conditions.join(" AND "));
    }
    if !group.is_empty() {
        let names = group.join(", ");
        sql = format!("{sql} GROUP BY {names} ORDER BY {names}");
    }
    format!(
        "SELECT coalesce(json_agg(q), '[]'::json)::text FROM ({sql} LIMIT {}) q",
        query.limit
    )
}

/// Compiles `query` for `model`; `today` (`YYYY-MM-DD`) anchors the range.
#[must_use]
pub fn compile(model: &Model, query: &TileQuery, today: &str) -> Compiled {
    let mut params = Vec::new();
    let sql = statement(model, query, today, &mut params);
    Compiled { sql, params }
}

/// The aggregates a person cleared only for the KPI class may ask for
/// (CLS-01.4): `min` and `max` are the value of one record, however large
/// the group. A new aggregate is decided here.
const fn hides_single_records(aggregate: crate::semantic::Aggregate) -> bool {
    use crate::semantic::Aggregate;
    match aggregate {
        Aggregate::Sum | Aggregate::Count | Aggregate::CountDistinct | Aggregate::Avg => true,
        Aggregate::Min | Aggregate::Max => false,
    }
}

/// Whether `query` asks only for measures that tell nothing of a single
/// record (CLS-01.4), for a person who gets aggregates only.
///
/// # Errors
///
/// The first measure that is one record's value, with its path.
pub fn aggregates_only(model: &Model, query: &TileQuery) -> Result<(), QueryError> {
    let single = query
        .measures
        .iter()
        .position(|name| !hides_single_records(model.measures[name].aggregate));
    single.map_or(Ok(()), |index| {
        Err(refuse(
            format!("measures[{index}]"),
            format!(
                "`{}` is the value of a single record; your clearance covers sums, counts and averages only",
                query.measures[index]
            ),
        ))
    })
}

/// The groups the minimum is counted over: every dimension of the model,
/// whatever the query groups or filters by, each column once and as the
/// text a filter compares (values that are equal but written differently
/// are groups of their own), and the query's time grain. A week is cut at
/// the month too, so that every grain's groups are made of the groups of
/// each finer grain.
fn finest_grouping(model: &Model, query: &TileQuery) -> Vec<String> {
    let mut group = Vec::new();
    for dimension in model.dimensions.values() {
        let column = format!("CAST({} AS text)", quote(&dimension.column));
        if !group.contains(&column) {
            group.push(column);
        }
    }
    if let (Some(grain), Some(time)) = (query.grain, &model.time) {
        let column = quote(&time.column);
        group.push(format!("date_trunc('{}', {column})", grain.key()));
        if grain == Grain::Week {
            group.push(format!("date_trunc('month', {column})"));
        }
    }
    group
}

/// The days of the offered ranges, ascending: where the ranges cut time.
fn cuts() -> Vec<u16> {
    let mut cuts: Vec<u16> = Range::ALL
        .iter()
        .filter_map(|(_, range)| match range {
            Range::Days(days) => Some(*days),
            Range::All => None,
        })
        .collect();
    cuts.sort_unstable();
    cuts
}

/// One count per slice of time between two cuts of the offered ranges:
/// the rows within the shortest range, between each range and the next
/// longer one, and outside the longest (also those without a time). The
/// slices and the groups together are the parts every answer is made of.
fn slices(time: &str, today: usize) -> Vec<String> {
    let within = |days: u16| format!("{time} > CAST(${today} AS date) - {days}");
    let cuts = cuts();
    let mut slices = Vec::new();
    let mut outside: Option<String> = None;
    for days in cuts {
        let condition = match &outside {
            None => within(days),
            Some(outside) => format!("{} AND {outside}", within(days)),
        };
        slices.push(format!("count(*) FILTER (WHERE {condition})"));
        outside = Some(format!("NOT {}", within(days)));
    }
    let rest = outside.map_or_else(String::new, |outside| {
        format!(" FILTER (WHERE {outside} OR {time} IS NULL)")
    });
    slices.push(format!("count(*){rest}"));
    slices
}

/// Whether the guard of `query` counts per slice of time: a query that
/// names a range or a grain is cut by time, and so is what it differs by
/// from one that is not.
fn cut_by_time(model: &Model, query: &TileQuery) -> bool {
    model.time.is_some() && (query.range != Range::All || query.grain.is_some())
}

/// The statement that counts the groups which keep `query` from being
/// answered with a minimum of `least` rows; see [`compile_guarded`].
fn guard(model: &Model, query: &TileQuery, least: u64, today: usize) -> String {
    let counts = match &model.time {
        Some(time) if cut_by_time(model, query) => slices(&quote(&time.column), today),
        _ => vec!["count(*)".to_owned()],
    };
    // No row is no group; fewer than the minimum is one too small.
    let too_small: Vec<String> = counts
        .iter()
        .map(|count| format!("{count} BETWEEN 1 AND {}", least - 1))
        .collect();
    let group = finest_grouping(model, query);
    let by = if group.is_empty() {
        String::new()
    } else {
        format!(" GROUP BY {}", group.join(", "))
    };
    format!(
        "SELECT count(*) FROM (SELECT 1 FROM {}.{}{by} HAVING {}) small",
        quote(&model.schema),
        quote(&model.table),
        too_small.join(" OR ")
    )
}

/// Compiles `query` for a person who gets aggregates only (CLS-01.4), with
/// a minimum of `least` rows (at least 2). The statement answers the JSON
/// `null` instead of rows, so nothing at all, unless every part of the
/// table holds no row or at least `least` rows. The parts are the groups
/// of all dimensions of the model together with the query's time grain,
/// each cut into the slices of time between the offered ranges when the
/// query names a range or a grain.
///
/// So every answer is a union of parts without a small one, and the parts
/// of any two queries are comparable: the dimensions are always all, and
/// the time partitions form a chain (none, slices, year, quarter, month,
/// week within month, day). Of any answers the finest has counted the
/// parts all of them are made of, so whatever is added and subtracted is
/// a union of such parts: a filter, another grouping, grain or range
/// isolates no group below the minimum (#951). Counting only what the
/// query itself groups and filters by is not enough: three answers over
/// different dimensions and times can meet in one row. Whether a query is
/// answered depends on its time grain and on whether it names a time at
/// all, never on its dimensions, its filters or which range it names.
#[must_use]
pub fn compile_guarded(model: &Model, query: &TileQuery, today: &str, least: u64) -> Compiled {
    let mut params = Vec::new();
    let answer = statement(model, query, today, &mut params);
    if cut_by_time(model, query) {
        // Only the slices count back from today; an unused parameter has
        // no type.
        params.push(today.to_owned());
    }
    let guard = guard(model, query, least.max(2), params.len());
    Compiled {
        sql: format!("SELECT CASE WHEN ({guard}) > 0 THEN 'null' ELSE ({answer}) END"),
        params,
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
