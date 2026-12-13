//! The flow of a work item from the event log (#23, WI-07): time per
//! column, flow time, waiting time and flow efficiency. The timeline of
//! events itself is `events.history`, under its rules for persons.

use serde::Serialize;
use serde_json::{Value, json};
use ulb_bundle_work_items::flow::{self as rules, Step};

use super::KEY;
use super::commands::item_space;
use crate::bundles::gitlab_sync::items::{PREFIX, visible_item};
use crate::events::log::ArtifactEvent;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

/// Time in one column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ColumnTime {
    pub column: String,
    pub ms: i64,
}

/// The flow as both doors and the page show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlowView {
    pub per_column: Vec<ColumnTime>,
    pub flow_ms: i64,
    pub waiting_ms: i64,
    pub efficiency_percent: Option<u8>,
    pub done: bool,
}

/// Where an event left the work item: the board's `column` once recorded,
/// else its state.
fn column_of(after: &Value) -> Option<String> {
    ["column", "state"]
        .iter()
        .find_map(|key| after.get(*key).and_then(Value::as_str))
        .map(str::to_owned)
}

/// The flow of work item `number` from its events, up to now.
///
/// # Errors
///
/// A database error.
pub async fn flow_of(number: u64) -> laravel::Result<FlowView> {
    let events = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq(PREFIX) & ArtifactEvent::artifact_number.eq(number))
        .order_by(ArtifactEvent::occurred_at)
        .order_by(ArtifactEvent::id)
        .get()
        .await?;
    let mut steps: Vec<Step> = Vec::new();
    for event in events {
        let Some(column) = event.after.as_ref().and_then(|after| column_of(&after.0)) else {
            continue;
        };
        // A change that leaves the column as it was is no step.
        if steps.last().is_some_and(|last| last.column == column) {
            continue;
        }
        steps.push(Step {
            at_ms: event.occurred_at.as_millisecond(),
            column,
        });
    }
    let flow = rules::flow(&steps, laravel::now().timestamp().as_millisecond());
    Ok(FlowView {
        per_column: flow
            .per_column
            .into_iter()
            .map(|(column, ms)| ColumnTime { column, ms })
            .collect(),
        flow_ms: flow.flow_ms,
        waiting_ms: flow.waiting_ms,
        efficiency_percent: flow.efficiency_percent,
        done: flow.done,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.flow", method: Method::Get, path: "/api/work-items/{item_id}/flow",
        status: 200,
        description: "The flow of a work item from its history: time per column (the board's column, else its \
            GitLab state) in milliseconds, flow time, waiting time and flow efficiency. The events themselves: \
            events.history with WI-<n>.",
        input_schema: || json!({
            "type": "object",
            "properties": { "item_id": { "type": "integer", "minimum": 1 } },
            "required": ["item_id"],
            "additionalProperties": false,
        }),
        run: show,
    }
}
inventory::submit! { CommandSpace { command: "work_items.flow", space: SpaceOf::Object(item_space) } }
inventory::submit! {
    ShowsNoPersons { command: "work_items.flow", reason: "durations per column of a work item, no events or actors (#23)" }
}

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        to_json(flow_of(item.id).await?)
    })
}
