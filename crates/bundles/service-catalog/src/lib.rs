//! Bundle `service-catalog` (#90; slices #92, #292, #91, #93; SVC-01 to
//! SVC-11): the internal service catalog of the library, free of the web
//! framework (`okf/ops/bundles.md`, `okf/architecture/service-catalog.md`).
//!
//! * [`data_set`]: the service core data set version 2.4 (Kerndatensatz
//!   Service) as a field table kept as data ([`data_set::DEFINITION`]):
//!   element, API label, type, list values, help text and the decision point
//!   from which a field is mandatory. Records are checked against it, in
//!   German only (SVC-08).
//! * [`phase`]: the five phases of service engineering with a decision point
//!   between each two; the status of the data set follows from the phase.
//! * [`api`]: the record as the API sends it, keyed by the data set's API
//!   labels, and who may read it by its visibility (SVC-10).
//! * [`lifecycle`]: the eight operating practices of a service, their
//!   `FitSM` processes and which a phase offers (SLC-01).
//! * [`health`]: health metrics of a service and how each stands against
//!   its target (SVC-11).

pub mod api;
pub mod data_set;
pub mod feedback;
pub mod health;
pub mod lifecycle;
pub mod parties;
pub mod phase;
pub mod project;

#[cfg(test)]
mod api_tests;
#[cfg(test)]
mod data_set_tests;
#[cfg(test)]
mod health_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod phase_tests;

/// The bundle's key.
pub const KEY: &str = "service-catalog";
