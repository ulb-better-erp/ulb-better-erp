//! The last check before a command runs: its input against the input
//! schema (#882). It comes after the hooks and switches, as Laravel answers
//! route model binding (`404`) and authorization before validation (`422`).

use laravel::validation::InvalidInput;
use ulb_core::registry as rules;

use super::{Call, Command};

/// Whether the input of `call` fits the schema of `command`.
///
/// # Errors
///
/// `404` when a path parameter breaks its rule, as a route whose parameter
/// does not match its constraint answers; else `422` with one error per
/// broken rule, naming the field and the rule but never the value.
pub fn check_input(command: &Command, call: &Call) -> laravel::Result<()> {
    let errors = rules::input_errors(&(command.input_schema)(), &call.input);
    if errors.is_empty() {
        return Ok(());
    }
    let params = rules::path_params(command.path);
    // A missing path parameter (only MCP can leave one out) is a missing
    // field, not an unknown object.
    if errors
        .iter()
        .any(|error| params.contains(&error.field.as_str()) && call.input.contains_key(&error.field))
    {
        return Err(laravel::abort(404));
    }
    let invalid = errors
        .into_iter()
        .fold(InvalidInput::new(), |all, error| all.with(error.field, error.message));
    Err(invalid.into())
}
