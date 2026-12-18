mod app;
pub mod changelog;
pub mod config;
mod console;
pub mod events;
pub mod http;
pub mod identity;
pub mod limits;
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
    pub mod ai_agent;
    pub mod approvals;
    pub mod automation;
    pub mod bi_platform;
    pub mod board;
    pub mod cadences_calendar;
    pub mod capacity;
    pub mod chat;
    pub mod customer_relations;
    pub mod doctype_engine;
    pub mod facilities;
    pub mod files;
    pub mod flight_levels;
    pub mod gitlab_sync;
    pub mod integrations;
    pub mod mail_gateway;
    pub mod metrics_reports;
    pub mod penpot_link;
    pub mod personnel;
    pub mod requirements;
    pub mod service_catalog;
    pub mod skills;
    pub mod sla_workflows;
    pub mod software_catalog;
    pub mod stakeholder_portal;
    pub mod strategy_okr;
    pub mod telephony;
    pub mod tickets;
    pub mod training;
    pub mod wiki;
    pub mod work_items;
    pub mod workflows;
}

pub use app::{configure, create};
