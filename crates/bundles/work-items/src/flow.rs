//! The flow of a work item from its history (WI-07, #23): time per column,
//! flow time, waiting time and flow efficiency. A "column" is where the
//! work item stood after an event: the board's column once the board
//! records one (`column` in the event's state), else its GitLab state
//! (`opened`, `closed`).

use std::collections::BTreeMap;

/// One change of column, in the order they happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Milliseconds since the epoch.
    pub at_ms: i64,
    /// The column after the change.
    pub column: String,
}

/// The flow as the full page shows it; durations in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    /// Time in each column, in the order the item first entered them.
    pub per_column: Vec<(String, i64)>,
    /// From the first step until done, or until now while not done.
    pub flow_ms: i64,
    /// Time in waiting columns within the flow time.
    pub waiting_ms: i64,
    /// Share of the flow time not waiting, in whole percent; `None` before
    /// any time passed.
    pub efficiency_percent: Option<u8>,
    /// Whether the item is done (last column a done column).
    pub done: bool,
}

/// Columns where work waits: the board's waiting columns once it marks
/// them; GitLab's states have none.
pub const WAITING: [&str; 4] = ["waiting", "blocked", "wartet", "blockiert"];

/// Columns where work is done.
pub const DONE: [&str; 3] = ["closed", "done", "erledigt"];

fn is_waiting(column: &str) -> bool {
    WAITING.contains(&column.to_lowercase().as_str())
}

fn is_done(column: &str) -> bool {
    DONE.contains(&column.to_lowercase().as_str())
}

/// The flow of `steps` (sorted by time; repeated columns count once each
/// time they are entered) up to `now_ms`.
#[must_use]
pub fn flow(steps: &[Step], now_ms: i64) -> Flow {
    let mut order: Vec<String> = Vec::new();
    let mut time: BTreeMap<String, i64> = BTreeMap::new();
    let mut waiting_ms = 0;
    let mut end = now_ms;
    for (index, step) in steps.iter().enumerate() {
        if !order.contains(&step.column) {
            order.push(step.column.clone());
        }
        let until = steps.get(index + 1).map_or(now_ms, |next| next.at_ms);
        let spent = (until - step.at_ms).max(0);
        if is_done(&step.column) {
            // Time after done is not flow; the first done ends the flow
            // unless the item is reopened later.
            if index + 1 == steps.len() {
                end = step.at_ms;
            }
            time.entry(step.column.clone()).or_default();
            continue;
        }
        *time.entry(step.column.clone()).or_default() += spent;
        if is_waiting(&step.column) {
            waiting_ms += spent;
        }
    }
    let start = steps.first().map_or(now_ms, |step| step.at_ms);
    let flow_ms = (end - start).max(0);
    let efficiency_percent = (flow_ms > 0).then(|| {
        let working = (flow_ms - waiting_ms).max(0);
        u8::try_from(working * 100 / flow_ms).unwrap_or(100)
    });
    Flow {
        per_column: order
            .into_iter()
            .map(|column| {
                let spent = time.get(&column).copied().unwrap_or_default();
                (column, spent)
            })
            .collect(),
        flow_ms,
        waiting_ms,
        efficiency_percent,
        done: steps.last().is_some_and(|step| is_done(&step.column)),
    }
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
