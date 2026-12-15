mod app;
pub mod changelog;
pub mod config;
mod console;
pub mod events;
pub mod http;
pub mod identity;
pub mod listeners;
pub mod migrations;
pub mod models;
pub mod org;
pub mod outbox;
pub mod references;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod spaces;
pub mod testing;
pub mod zones;

// Own group, so slices that add a module above do not touch this line.
pub mod registry;

// Roles (#9), declared ahead of the slice (central-lists pattern).
pub mod roles;

// Flag "möglicherweise V4" (#116), declared ahead of the slice.
pub mod v4_flags;

// Feature bundles (okf/ops/bundles.md): the Laravel glue of each bundle
// crate, one line per bundle, sorted. Declared a wave ahead of the slices
// (central-lists pattern), so bundle slices never edit this file.
pub mod bundles {
    pub mod approvals;
    pub mod bi_platform;
    pub mod chat;
    pub mod files;
    pub mod gitlab_sync;
    pub mod mail_gateway;
    pub mod penpot_link;
    pub mod requirements;
    pub mod sla_workflows;
    pub mod software_catalog;
    pub mod stakeholder_portal;
    pub mod tickets;
    pub mod wiki;
    pub mod work_items;
    pub mod workflows;
}

pub use app::{configure, create};
