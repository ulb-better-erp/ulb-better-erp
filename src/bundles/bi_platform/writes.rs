//! The write commands of the bundle `bi-platform`, each declared next to
//! its command (`every_bi_read_command_declares_its_datasets`).

/// A command of the bundle that changes something, declared next to the
/// command (`inventory::submit!`) instead of in one list here, so a new
/// write edits no shared file; every other command is a read and must be
/// in [`GATED_READS`](super::GATED_READS) or
/// [`GATED_POST_READS`](super::GATED_POST_READS).
#[derive(Debug)]
pub struct Write(pub &'static str);

inventory::collect!(Write);

/// Every declared [`Write`] of the bundle.
#[must_use]
pub fn writes() -> Vec<&'static str> {
    inventory::iter::<Write>.into_iter().map(|write| write.0).collect()
}
