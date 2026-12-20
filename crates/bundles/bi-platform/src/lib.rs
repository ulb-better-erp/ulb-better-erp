//! Bundle `bi-platform` (#373, first slice #370; BI-06, DAC-02): the
//! dataset registry, free of the web framework
//! (`okf/architecture/bi-platform.md`, `okf/architecture/data-access.md`).
//!
//! * A dataset is what BI shows: a gold table, later a model of the
//!   semantic layer (#411). It names the catalog services it is computed
//!   from; a dataset without a source is refused ([`check`]), so nothing
//!   escapes the data-class rule by naming none.
//! * Who sees a dataset is decided elsewhere, by one rule
//!   (`ulb_core::zone::data_access::may_view` over the sources' classes and
//!   owning units); this crate only checks what is registered.

use std::collections::BTreeSet;

use thiserror::Error;
pub use ulb_pipeline as pipeline;
use ulb_pipeline::{Kind, Spec};

/// The bundle's key.
pub const KEY: &str = "bi-platform";

/// Most datasets of one installation [V].
pub const MAX_DATASETS: usize = 2000;

/// Most source services of one dataset [V].
pub const MAX_SOURCES: usize = 50;

/// Longest title.
pub const MAX_TITLE: usize = 200;

/// Longest description.
pub const MAX_DESCRIPTION: usize = 2000;

/// Longest key.
const MAX_KEY: usize = 64;

/// Longest catalog reference.
const MAX_REFERENCE: usize = 255;

/// A dataset as given to the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatasetInput {
    /// Key, `snake_case`, such as `lead_time_per_team`.
    pub key: String,
    /// Title shown to viewers.
    pub title: String,
    /// What it shows.
    pub description: String,
    /// Catalog references of the source services, such as
    /// `component:default/opac`.
    pub sources: Vec<String>,
}

/// A dataset that passed [`check`]: references lowercased, sorted, unique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dataset {
    pub key: String,
    pub title: String,
    pub description: String,
    pub sources: Vec<String>,
}

/// Why a dataset is refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DatasetError {
    #[error("key: lowercase letters, digits and `_`, starting with a letter, at most {MAX_KEY} characters")]
    Key,
    #[error("title: 1 to {MAX_TITLE} characters")]
    Title,
    #[error("description: at most {MAX_DESCRIPTION} characters")]
    Description,
    #[error("sources: a dataset names at least one source service")]
    NoSource,
    #[error("sources: at most {MAX_SOURCES} source services")]
    TooManySources,
    #[error("sources: `{0}` is no catalog reference (kind:namespace/name)")]
    Reference(String),
}

/// Whether `key` is a dataset key.
#[must_use]
pub fn is_key(key: &str) -> bool {
    let mut chars = key.chars();
    key.len() <= MAX_KEY
        && chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Whether `reference` has the shape of a catalog reference,
/// `kind:namespace/name` (compared lowercase).
#[must_use]
pub fn is_reference(reference: &str) -> bool {
    let part = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    reference.len() <= MAX_REFERENCE
        && reference
            .split_once(':')
            .and_then(|(kind, rest)| rest.split_once('/').map(|(namespace, name)| (kind, namespace, name)))
            .is_some_and(|(kind, namespace, name)| part(kind) && part(namespace) && part(name))
}

/// Checks a dataset.
///
/// # Errors
///
/// The first rule `input` breaks.
pub fn check(input: &DatasetInput) -> Result<Dataset, DatasetError> {
    if !is_key(&input.key) {
        return Err(DatasetError::Key);
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE {
        return Err(DatasetError::Title);
    }
    let description = input.description.trim();
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(DatasetError::Description);
    }
    let mut sources = BTreeSet::new();
    for reference in &input.sources {
        let reference = reference.trim().to_lowercase();
        if !is_reference(&reference) {
            return Err(DatasetError::Reference(reference));
        }
        sources.insert(reference);
    }
    if sources.is_empty() {
        return Err(DatasetError::NoSource);
    }
    if sources.len() > MAX_SOURCES {
        return Err(DatasetError::TooManySources);
    }
    Ok(Dataset {
        key: input.key.clone(),
        title: title.to_owned(),
        description: description.to_owned(),
        sources: sources.into_iter().collect(),
    })
}

pub mod git;
pub mod llm;
pub mod query;
pub mod semantic;
pub mod spec;

/// Most pipelines of one installation [V].
pub const MAX_PIPELINES: usize = 500;

/// Most versions of one pipeline [V]; versions are never deleted, so this
/// bounds the table.
pub const MAX_VERSIONS: usize = 1000;

/// The catalog services every source node of `spec` reads, lowercased,
/// sorted, unique: their data classes decide who may author and see the
/// pipeline (PIPE-09). Inputs from other pipelines add the services of
/// those pipelines' sources when they are deployed (#376).
#[must_use]
pub fn pipeline_sources(spec: &Spec) -> Vec<String> {
    spec.nodes
        .iter()
        .filter_map(|node| match &node.kind {
            Kind::Source { services, .. } => Some(services.iter().map(|service| service.to_lowercase())),
            _ => None,
        })
        .flatten()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
