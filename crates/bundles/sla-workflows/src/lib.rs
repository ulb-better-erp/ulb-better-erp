//! Bundle `sla-workflows` (#46, slice #47; TKT-05, TKT-07, TKT-08): the
//! central catalog of request categories, each naming the flow its tickets
//! run on and its SLA, free of the web framework (`okf/ops/bundles.md`,
//! `okf/architecture/sla-workflows.md`).
//!
//! * [`sla`]: an SLA (time to resolve, counted around the clock or in
//!   service hours with holidays) and the deadline it gives a ticket opened
//!   at a moment, in the library's time zone.
//! * [`category`]: what a category of the catalog holds and its checks.

pub mod category;
pub mod sla;

#[cfg(test)]
mod category_tests;
#[cfg(test)]
mod sla_tests;

/// The bundle's key.
pub const KEY: &str = "sla-workflows";
