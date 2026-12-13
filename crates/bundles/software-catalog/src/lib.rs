//! Bundle `software-catalog` (#335, CAT-01..05): a catalog of the
//! department's software in Backstage's own descriptor format
//! (`catalog-info.yaml`), free of the web framework.
//!
//! * [`yaml`]: YAML in and out, with size, node and depth limits.
//! * [`entity`]: references, validation per kind, relations, key order.
//! * [`view`]: what the pages and commands show (list, filters, detail).
//! * [`gitlab`]: the `catalog-info.yaml` of a GitLab project, read by blob id.
//! * [`change`]: an edit as a merge request (fields per kind, file rewritten).
//! * [`docs`]: `TechDocs`, Markdown read into allow-listed elements.
//! * [`meta`]: what the department records beside the file (DocType-like fields).
//! * [`read_file`] and [`write_file`]: a whole file, several documents.
//!
//! The glue (store, commands, pages, demo set) is the application module
//! `crate::bundles::software_catalog` (`okf/architecture/software-catalog.md`).

pub mod change;
pub mod docs;
pub mod entity;
pub mod gitlab;
pub mod meta;
pub mod view;
pub mod yaml;

use serde::Serialize;
use serde_json::Value;

pub use entity::{Entity, EntityRef, Kind, Problem, Relation};
pub use yaml::YamlError;

/// The bundle's key.
pub const KEY: &str = "software-catalog";

/// The file name Backstage looks for.
pub const FILE_NAME: &str = "catalog-info.yaml";

/// The demo set's catalog (`demo:seed`, never loaded on its own): two
/// domains of an invented library with systems, components, APIs and
/// resources.
pub const DEMO: &str = include_str!("../fixtures/demo-catalog.yaml");

/// The demo project's docs (#340): `mkdocs.yml` at the top, pages and a
/// picture below `docs/`, by path in the repository.
pub const DEMO_DOCS: [(&str, &[u8]); 5] = [
    ("mkdocs.yml", include_bytes!("../fixtures/demo-docs/mkdocs.yml")),
    ("docs/index.md", include_bytes!("../fixtures/demo-docs/docs/index.md")),
    (
        "docs/betrieb/suchindex.md",
        include_bytes!("../fixtures/demo-docs/docs/betrieb/suchindex.md"),
    ),
    (
        "docs/betrieb/stoerungen.md",
        include_bytes!("../fixtures/demo-docs/docs/betrieb/stoerungen.md"),
    ),
    (
        "docs/img/aufbau.png",
        include_bytes!("../fixtures/demo-docs/docs/img/aufbau.png"),
    ),
];

/// A file read: its accepted entities and, per refused document, its
/// problems.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileRead {
    pub entities: Vec<Entity>,
    /// `(document number from 1, problem)`.
    pub problems: Vec<(usize, Problem)>,
}

/// Reads a `catalog-info.yaml`: a document with problems is refused, the
/// others are taken (as Backstage does per document).
///
/// # Errors
///
/// [`YamlError`] when the file as a whole cannot be read.
pub fn read_file(text: &str) -> Result<FileRead, YamlError> {
    let mut read = FileRead {
        entities: Vec::new(),
        problems: Vec::new(),
    };
    for (index, document) in yaml::load(text)?.iter().enumerate() {
        match entity::read(document) {
            Ok(entity) => read.entities.push(entity),
            Err(problems) => read
                .problems
                .extend(problems.into_iter().map(|problem| (index + 1, problem))),
        }
    }
    Ok(read)
}

/// `documents` as a `catalog-info.yaml`, keys in the canonical order.
#[must_use]
pub fn write_file(documents: &[Value]) -> String {
    let ordered: Vec<Value> = documents.iter().map(entity::canonical).collect();
    yaml::dump(&ordered)
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
mod transport_tests;
