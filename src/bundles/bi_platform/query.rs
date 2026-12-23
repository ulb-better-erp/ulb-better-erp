//! A tile query at run time (#412, BI-10): the model passes the gate of
//! its dataset ([`super::semantic::model`], `404` when hidden), the input
//! is checked against the model and compiled to bound SQL by the crate
//! (`ulb_bundle_bi_platform::query`), and the statement runs with the read
//! role of the model's class ([`super::warehouse`]). Nobody writes SQL:
//! not the person, not the builder, not the LLM.

use serde::Serialize;
use serde_json::{Map, Value};
use ulb_bundle_bi_platform::query::{check, compile_with_minimum};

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
    // CLS-01.4: cleared only for the KPI classes, small groups are left out.
    let least = (access == super::Access::Aggregates).then(super::warehouse::min_group_rows);
    let compiled = compile_with_minimum(model, &query, &today(), least);
    let rows = super::warehouse::run(&model.schema, &compiled).await?;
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
