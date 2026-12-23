//! A tile query at run time (#412, BI-10): the model passes the gate of
//! its dataset ([`super::semantic::model`], `404` when hidden), the input
//! is checked against the model and compiled to bound SQL by the crate
//! (`ulb_bundle_bi_platform::query`), and the statement runs with the read
//! role of the model's class ([`super::warehouse`]). Nobody writes SQL:
//! not the person, not the builder, not the LLM.

use serde::Serialize;
use serde_json::{Map, Value};
use ulb_bundle_bi_platform::query::{QueryError, aggregates_only, check, compile, compile_guarded};

/// The answer of a tile query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Answer {
    pub model: String,
    /// The columns in order: `time` when grouped by time, then the
    /// dimensions, then the measures.
    pub columns: Vec<String>,
    /// One object per row, keyed by column.
    pub rows: Value,
    pub row_count: usize,
    /// The query reached its limit, so rows may be missing.
    pub truncated: bool,
}

/// The answer to a person cleared for the KPI class only when a part of
/// the dataset is below the minimum (CLS-01.4): the same whatever the
/// query groups or filters by.
pub const TOO_FINE: &str = "query: this dataset has groups, over all its dimensions and at this fineness of time, that \
    hold fewer rows than your clearance allows";

fn today() -> String {
    laravel::now().timestamp().strftime("%Y-%m-%d").to_string()
}

/// Runs the tile query `input` for `user_id`.
///
/// # Errors
///
/// `404` when the model is missing or hidden, `422` with the path and rule
/// the input breaks, `503`/`504` from the warehouse; a database error.
pub async fn run(user_id: u64, input: &Map<String, Value>) -> laravel::Result<Answer> {
    let name = input.get("model").and_then(Value::as_str).unwrap_or_default();
    let (model, access) = super::semantic::model_with_access(user_id, name).await?;
    let query = check(model, input).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let unprocessable = |error: QueryError| laravel::abort_with(422, error.to_string());
    let compiled = if access == super::Access::Aggregates {
        // CLS-01.4: cleared only for the KPI classes.
        aggregates_only(model, &query).map_err(unprocessable)?;
        compile_guarded(model, &query, &today(), super::warehouse::min_group_rows())
    } else {
        compile(model, &query, &today())
    };
    let rows = super::warehouse::run(&model.schema, &compiled).await?;
    if access == super::Access::Aggregates && rows.is_null() {
        return Err(laravel::abort_with(422, TOO_FINE));
    }
    let row_count = rows.as_array().map_or(0, Vec::len);
    let mut columns = Vec::new();
    if query.grain.is_some() {
        columns.push("time".to_owned());
    }
    columns.extend(query.dimensions.iter().cloned());
    columns.extend(query.measures.iter().cloned());
    Ok(Answer {
        model: model.name.clone(),
        columns,
        rows,
        row_count,
        truncated: row_count >= usize::try_from(query.limit).unwrap_or(usize::MAX),
    })
}
