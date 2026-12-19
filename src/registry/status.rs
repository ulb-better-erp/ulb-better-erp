//! The status a REST answer carries when it depends on the result: a
//! command declares `status` for its usual success (such as `201` for
//! "created") and may add an [`AnswerStatus`] for the other one (such as
//! `200` for "was there already"). MCP carries no such status.

use serde_json::Value;

use super::Command;

/// The status of one command's successful REST answer, from its value.
#[derive(Debug)]
pub struct AnswerStatus {
    /// The command's name.
    pub command: &'static str,
    /// The status for `value`.
    pub of: fn(&Value) -> u16,
}

inventory::collect!(AnswerStatus);

/// The status REST answers `command`'s success `value` with: the one its
/// [`AnswerStatus`] names, else the command's own.
#[must_use]
pub fn of(command: &Command, value: &Value) -> u16 {
    inventory::iter::<AnswerStatus>
        .into_iter()
        .find(|declared| declared.command == command.name)
        .map_or(command.status, |declared| (declared.of)(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declared_status_replaces_the_commands_and_names_a_command() {
        for declared in inventory::iter::<AnswerStatus> {
            let command = crate::registry::command(declared.command)
                .unwrap_or_else(|| panic!("AnswerStatus names no command `{}`", declared.command));
            let status = of(command, &Value::Null);
            assert!((200..300).contains(&status), "{}: {status}", declared.command);
        }
    }
}
