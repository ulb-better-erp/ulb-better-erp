//! The command lists of the dashboards, the chat and the LLM providers
//! (#413, #415, #416), in a file of their own so the slices do not grow
//! `mod.rs`, which every slice of the bundle edits
//! (`every_bi_read_command_declares_its_datasets` checks them against the
//! registry).

/// Reads of the dashboards, the spec (#413) and the chat (#416), gated like
/// [`super::GATED_READS`]: each answers only through [`super::visible`]
/// (`spec.validate` and the draft of the pipeline editor, #422, are `POST`s
/// with a spec as their body).
pub const DASHBOARD_READS: [&str; 7] = [
    "bi_platform.chat.ask",
    "bi_platform.dashboards.diff",
    "bi_platform.dashboards.history",
    "bi_platform.dashboards.index",
    "bi_platform.dashboards.show",
    "bi_platform.pipelines.draft",
    "bi_platform.spec.validate",
];

/// Reads that show no data of a dataset, with the reason.
pub const UNGATED_READS: [(&str, &str); 4] = [
    (
        "bi_platform.chat.turns",
        "the caller's own questions, no data of a dataset",
    ),
    (
        "bi_platform.llm.providers.index",
        "provider configuration for holders of bi_platform.llm.manage, no data",
    ),
    (
        "bi_platform.secrets.index",
        "names and classes of import secrets within the caller's clearance, never a value (PIPE-16)",
    ),
    (
        "bi_platform.spec.schema",
        "the JSON Schema of the format, the same for everyone",
    ),
];

/// The writes of the dashboards, the LLM providers (#413, #415) and the
/// import secrets (PIPE-16), beside [`super::Write`].
pub const DASHBOARD_WRITES: [&str; 7] = [
    "bi_platform.dashboards.restore",
    "bi_platform.dashboards.save",
    "bi_platform.dashboards.store",
    "bi_platform.llm.providers.save",
    "bi_platform.llm.providers.test",
    "bi_platform.secrets.destroy",
    "bi_platform.secrets.store",
];
