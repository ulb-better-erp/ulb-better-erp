//! Bundle `gitlab-sync` (#17): the Laravel glue of `ulb_bundle_gitlab_sync`
//! (`okf/architecture/gitlab-sync.md`). Slice #18: the configured GitLab
//! instance with its health check for the operator, and the links between
//! organisation units and the GitLab groups of department and teams
//! (GRD-01, GRD-03, GRD-10). Slice #19: work items stored as GitLab
//! issues, synced both ways (GRD-07, GRD-08, GRD-09, ANF-09). Every action
//! is a registry command, so REST and MCP reach it alike, under the
//! bundle's switch. Slice #20: merge requests, pipelines and environments
//! of a work item (ANF-02, WI-10), kept fresh by GitLab's webhooks.

mod classes;
pub mod commands;
mod console;
pub mod delivery;
pub mod items;
pub mod models;
pub mod settings;
pub mod sync;
pub mod transport;

use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

pub use ulb_bundle_gitlab_sync::KEY;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[],
        description: "GitLab as the store of work items: connection, health, groups as organisation units, work items synced both ways",
    }
}

/// The key that lets an operator see the connection and link groups.
pub const MANAGE: &str = "gitlab_sync.manage";

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: true,
        description: "See the GitLab connection and link organisation units to GitLab groups (only on roles of the root unit).",
    }
}

/// The key that lets a team create and change its work items (stored in
/// GitLab). Reading needs no key: whoever sees the unit sees its work.
pub const ITEMS_WRITE: &str = "gitlab_sync.items.write";

inventory::submit! {
    PermissionEntry {
        key: ITEMS_WRITE,
        root_only: false,
        description: "Create work items of a team unit and change their title and state; they are stored in GitLab.",
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "its work items are found through the bundle work-items, whose page shows them" }
}
