//! A category of the central catalog (TKT-07, TKT-08): a name the team
//! picks on a ticket, the flow its tickets run on (a workflow; none means
//! the workflow bound to tickets) and its SLA. "VPN-Zugang für Gast" names
//! a short flow without the test step that "VPN-Zugang" has.

use serde::Deserialize;

use crate::sla::{self, Sla};

/// Most categories of one installation [V].
pub const MAX_CATEGORIES: usize = 200;

/// Longest name.
pub const MAX_NAME: usize = 80;

/// What a manager sends for a category.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub name: String,
    /// The workflow its tickets run on; none for the one bound to tickets.
    #[serde(default)]
    pub workflow_id: Option<u64>,
    pub sla: Sla,
}

/// The input, checked and trimmed.
///
/// # Errors
///
/// A name of 0 or more than [`MAX_NAME`] characters or with a control
/// character, or an SLA that `sla::check` refuses.
pub fn check(mut input: Input) -> Result<Input, String> {
    input.name = input.name.trim().to_owned();
    let length = input.name.chars().count();
    if length == 0 || length > MAX_NAME {
        return Err(format!("name is 1 to {MAX_NAME} characters"));
    }
    if input.name.chars().any(char::is_control) {
        return Err("name holds a control character".to_owned());
    }
    sla::check(&input.sla)?;
    Ok(input)
}
