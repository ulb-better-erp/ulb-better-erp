//! Links of catalog services to connection kinds (#369, DAC-01,
//! `okf/architecture/data-access.md` section 3).
//!
//! STUB of the red tests (`tests/data_connection_links.rs`): the signature
//! only; the implementation follows.

use crate::outbox::Connection;

/// Why data of `service` (an entity reference such as
/// `system:default/opac`) may not move over `connection` now, or `None`
/// when it may. Computed at every transfer from the current classes.
pub async fn held_for(connection: Connection, service: &str) -> Option<String> {
    let _ = (connection, service);
    None
}
