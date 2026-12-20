//! Bundle `bi-platform` (#373, first slice #370; BI-06, DAC-02): the
//! dataset registry and the one gate every BI read goes through
//! (`okf/architecture/bi-platform.md`).
//!
//! * **See a dataset:** whoever [`visible`] lets through: the zone admits
//!   the highest data class of its source services, and the person's
//!   clearance (`data_access.read.v2`/`.v3` on the owning unit, V1 for
//!   everyone) reaches the class of every source. Hidden and missing
//!   datasets answer the same `404`; lists leave hidden ones out without a
//!   count.
//! * **Register a dataset:** [`MANAGE`] on the root. Every dataset names at
//!   least one source service of the catalog.
//!
//! The rules of what a dataset is are in the crate
//! `ulb_bundle_bi_platform`; the data class of a service comes from
//! `crate::bundles::software_catalog::data_class` (#368).

mod commands;
mod console;
mod datasets;
mod demo;
pub mod deploy;
pub mod llm;
mod models;
mod pipeline_commands;
pub mod pipelines;
mod secret_commands;
pub mod secrets;
pub mod semantic;

pub mod dashboards;
pub mod query;
pub mod warehouse;

use ulb_core::{Classified, InformationClass};

pub use datasets::{DatasetView, index, register, show, store, visible};
pub use models::{BiDashboard, BiDashboardVersion, BiDataset, BiLlmProvider, BiPipeline, BiPipelineVersion};

use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = ulb_bundle_bi_platform::KEY;

/// The key that lets an account register datasets.
pub const MANAGE: &str = "bi_platform.manage";

/// Reads of the dashboards and the spec (#413), gated like
/// [`GATED_READS`]: each answers only through [`visible`]
/// (`spec.validate` is a `POST`, it takes the spec as its body).
pub const DASHBOARD_READS: [&str; 5] = [
    "bi_platform.dashboards.diff",
    "bi_platform.dashboards.history",
    "bi_platform.dashboards.index",
    "bi_platform.dashboards.show",
    "bi_platform.spec.validate",
];

/// Reads that show no data of a dataset, with the reason.
pub const UNGATED_READS: [(&str, &str); 2] = [
    (
        "bi_platform.llm.providers.index",
        "provider configuration for holders of bi_platform.llm.manage, no data",
    ),
    (
        "bi_platform.spec.schema",
        "the JSON Schema of the format, the same for everyone",
    ),
];

/// The writes of the dashboards and the LLM providers (#413, #415), beside
/// [`WRITES`].
pub const DASHBOARD_WRITES: [&str; 5] = [
    "bi_platform.dashboards.restore",
    "bi_platform.dashboards.save",
    "bi_platform.dashboards.store",
    "bi_platform.llm.providers.save",
    "bi_platform.llm.providers.test",
];

/// Every read command of the bundle: each answers only through [`visible`],
/// or for secrets through the same rule on the root (`data_access::may_view`)
/// (`every_bi_read_command_declares_its_datasets` checks the list against
/// the registry).
pub const GATED_READS: [&str; 11] = [
    "bi_platform.datasets.index",
    "bi_platform.datasets.show",
    "bi_platform.models.index",
    "bi_platform.models.show",
    "bi_platform.pipelines.index",
    "bi_platform.pipelines.show",
    "bi_platform.pipelines.export",
    "bi_platform.pipelines.versions",
    "bi_platform.pipelines.deployed",
    "bi_platform.pipelines.diff",
    "bi_platform.secrets.index",
];

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["software-catalog"],
        description: "BI platform: datasets from the gold layer, shown by the data class of their source services (BI-06, DAC-02).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: true,
        description: "Register datasets of the BI platform and the services they come from.",
    }
}

inventory::submit! {
    PermissionEntry {
        key: pipelines::VIEW,
        root_only: true,
        description: "See the warehouse pipelines whose source services are within the clearance (PIPE-09).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: pipelines::AUTHOR,
        root_only: true,
        description: "Save versions of warehouse pipelines whose source services are within the clearance (PIPE-09).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: pipelines::PYTHON,
        root_only: true,
        description: "Save pipeline versions with Python nodes, in addition to authoring (PIPE-11).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: deploy::DEPLOY,
        root_only: true,
        description: "Deploy versions of warehouse pipelines that someone else saved (four eyes, PIPE-10).",
    }
}

/// A pipeline names nodes, SQL and catalog services, never a person [D].
impl Classified for BiPipeline {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A version holds the file of a pipeline and its author's account id.
impl Classified for BiPipelineVersion {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A dataset names a title and catalog services, never a person; its rows
/// stay in the warehouse [D].
impl Classified for BiDataset {
    const CLASS: InformationClass = InformationClass::V2;
}

inventory::submit! {
    PermissionEntry {
        key: dashboards::EDIT,
        root_only: false,
        description: "Save, restore and version the dashboards in the spaces of a team.",
    }
}

/// A dashboard names a title and measures of the semantic layer; filter
/// values in its spec are values of V2 gold tables at most.
impl Classified for BiDashboard {
    const CLASS: InformationClass = InformationClass::V2;
}

impl Classified for BiDashboardVersion {
    const CLASS: InformationClass = InformationClass::V2;
}

inventory::submit! {
    PermissionEntry {
        key: llm::MANAGE_LLM,
        root_only: true,
        description: "Configure the LLM providers of the BI chat: endpoints, models, key files and budgets.",
    }
}

/// A provider names an endpoint, models and the path of a key file; the
/// key itself is never stored [D].
impl Classified for BiLlmProvider {
    const CLASS: InformationClass = InformationClass::V2;
}

inventory::submit! {
    crate::outbox::connections::KindSource { bundle: KEY, kinds: || Box::pin(llm::connection_kinds()) }
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "dashboards are listed on the BI page of a space (#414); datasets are found on the dashboards that use them" }
}

/// Reads of the bundle beside [`GATED_READS`] whose method is not `GET`
/// (a tile query takes a JSON body): each answers only through [`visible`]
/// as well (`every_bi_read_command_declares_its_datasets`).
pub const GATED_POST_READS: [&str; 1] = ["bi_platform.query"];

/// The commands of the bundle that change something; every other command
/// is a read and must be in [`GATED_READS`] or [`GATED_POST_READS`].
pub const WRITES: [&str; 6] = [
    "bi_platform.datasets.store",
    "bi_platform.pipelines.import",
    "bi_platform.pipelines.deploy",
    "bi_platform.pipelines.restore",
    "bi_platform.secrets.store",
    "bi_platform.secrets.destroy",
];

/// A secret shows its name, class and an account id; its value is
/// encrypted and never shown (PIPE-16).
impl Classified for secrets::BiPipelineSecret {
    const CLASS: InformationClass = InformationClass::V2;
}
