//! Commands whose answer is the data of one catalog service (#369): the
//! MCP door answers them only while the connection `mcp-client` is cleared
//! for that service's data class.
//!
//! STUB of the red tests (`tests/data_connection_links.rs`): the
//! declaration only; no command declares it yet.

use serde_json::{Map, Value};

/// A command whose answer is the data of one catalog service, declared
/// with `inventory::submit!` next to the command.
#[derive(Debug)]
pub struct ServiceAnswer {
    /// The command's name.
    pub command: &'static str,
    /// The entity reference of the service the input names, such as
    /// `system:default/opac`; `None` when the input names none.
    pub service: fn(&Map<String, Value>) -> Option<String>,
}

inventory::collect!(ServiceAnswer);

/// Every [`ServiceAnswer`] declaration.
#[must_use]
pub fn service_answers() -> Vec<&'static ServiceAnswer> {
    inventory::iter::<ServiceAnswer>.into_iter().collect()
}
