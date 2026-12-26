//! The pipeline format `ulb-pipeline/1` of the bundle `bi-platform` (#420,
//! PIPE-02..PIPE-08, `okf/architecture/bi-pipelines.md`). A crate of its
//! own, not a bundle: the bundle's crate, `cargo xtask` and later the
//! editor's glue all read pipelines with it.
//!
//! A pipeline is one Python file in a restricted form: a docstring, one
//! import, one `pipeline(...)` call, then one decorated function per node.
//! A parameter name is an edge to the node of that name (as in Hamilton).
//! Because the file holds nothing but nodes and edges, the node editor and
//! an IDE edit the same thing:
//!
//! * [`parse`] reads a file statically (nothing is ever run) into a
//!   [`Spec`], or refuses it with line and reason;
//! * [`write`] writes a [`Spec`] in the one canonical form, which a
//!   Black-style formatter (`ruff format`) leaves unchanged;
//! * [`validate`] checks the rules of the layers, the edges and the SQL;
//! * [`gold_tables`] lists the gold tables of deployed pipelines with the
//!   schema of their computed class (for the semantic layer, #411).
//!
//! `write(&parse(text)?)` is `text` for every canonical file, and
//! `parse(&write(&spec))` is `spec` for every valid spec.

mod calls;
mod classes;
mod diff;
mod lex;
mod parse;
pub mod sample;
mod tables;
mod validate;
mod write;

pub use classes::{GoldTable, Lineage, classes, classes_with, gold_tables, gold_tables_with, schema};
pub use diff::{Change, What, diff};
pub use parse::parse;
pub use validate::validate;
pub use write::write;

use serde::{Deserialize, Serialize};

/// The name and version of the format, also the `format` of its JSON.
pub const FORMAT: &str = "ulb-pipeline/1";

/// The module the decorators are imported from (`bi/sdk/ulb_pipelines`).
pub const MODULE: &str = "ulb_pipelines";

/// Largest file the parser reads (P7).
pub const MAX_BYTES: usize = 256 * 1024;

/// Most nodes in one pipeline (P7).
pub const MAX_NODES: usize = 200;

/// The schedules a pipeline may name (Airflow presets) besides none.
pub const SCHEDULES: [&str; 3] = ["@hourly", "@daily", "@weekly"];

/// One pipeline: what a file holds, and what is stored and deployed as
/// JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    /// Always [`FORMAT`].
    pub format: String,
    /// Unique key, `[a-z][a-z0-9_]{2,40}`; also the DAG id.
    pub key: String,
    /// Title shown in the platform.
    pub title: String,
    /// An Airflow preset of [`SCHEDULES`], or none (runs only on demand).
    pub schedule: Option<String>,
    /// The module docstring.
    pub doc: String,
    /// The nodes in file order (the order within a layer column).
    pub nodes: Vec<Node>,
}

/// One node: one function of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// The function's name: the layer, an underscore, the table name.
    pub name: String,
    /// The function's docstring, empty when it has none.
    pub doc: String,
    /// The parameters: names of the nodes this node reads.
    pub inputs: Vec<String>,
    /// What the node does.
    #[serde(flatten)]
    pub kind: Kind,
}

/// What a node does, with the arguments of its decorator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Kind {
    /// `@source(api=…, services=[…])`: loads one endpoint of the platform's
    /// REST API into bronze, with the technical account.
    Source {
        /// The path of the endpoint, starting with `/api/`.
        api: String,
        /// The catalog services the endpoint's data comes from; their data
        /// class decides the class of everything downstream.
        services: Vec<String>,
    },
    /// `@sql(layer=…)`: one `SELECT` over the inputs, named `{input}`.
    Sql {
        /// Silver or gold.
        layer: Layer,
        /// The query, without the indentation of the file.
        sql: String,
    },
    /// `@python(layer=…)`: rows in, rows out, in the isolated runner
    /// (PIPE-11, #423).
    Python {
        /// Silver or gold.
        layer: Layer,
        /// The function's body after its docstring, without the
        /// indentation of the function.
        code: String,
    },
}

/// A medallion layer, from raw to marts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// Raw data as loaded.
    Bronze,
    /// Cleaned and conformed.
    Silver,
    /// Marts that dashboards read.
    Gold,
}

impl Layer {
    /// All layers, from raw to marts.
    pub const ALL: [Self; 3] = [Self::Bronze, Self::Silver, Self::Gold];

    /// The name in files, JSON and node names.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bronze => "bronze",
            Self::Silver => "silver",
            Self::Gold => "gold",
        }
    }

    /// The layer named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layer| layer.name() == name)
    }

    /// The layer a node name starts with (`silver_items` is silver).
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        let (prefix, rest) = name.split_once('_')?;
        Self::named(prefix).filter(|_| !rest.is_empty())
    }
}

impl Kind {
    /// The layer the node writes.
    #[must_use]
    pub const fn layer(&self) -> Layer {
        match self {
            Self::Source { .. } => Layer::Bronze,
            Self::Sql { layer, .. } | Self::Python { layer, .. } => *layer,
        }
    }

    /// The decorator's name in the file.
    #[must_use]
    pub const fn decorator(&self) -> &'static str {
        match self {
            Self::Source { .. } => "source",
            Self::Sql { .. } => "sql",
            Self::Python { .. } => "python",
        }
    }
}

impl Node {
    /// The table the node writes: its name without the layer prefix.
    #[must_use]
    pub fn table(&self) -> &str {
        self.name.split_once('_').map_or(self.name.as_str(), |(_, table)| table)
    }
}

/// Why a file or a spec is refused: the line of the file (0 when the
/// problem is not on one line) and the reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// 1-based line of the file, 0 for the whole file or a spec.
    pub line: usize,
    /// What is wrong, as one sentence.
    pub reason: String,
}

impl Problem {
    /// A problem on `line`.
    #[must_use]
    pub fn at(line: usize, reason: impl Into<String>) -> Self {
        Self {
            line,
            reason: reason.into(),
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line == 0 {
            formatter.write_str(&self.reason)
        } else {
            write!(formatter, "line {}: {}", self.line, self.reason)
        }
    }
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod format_tests;

#[cfg(test)]
#[path = "rules_tests.rs"]
mod rules_tests;

#[cfg(test)]
#[path = "calls_tests.rs"]
mod calls_tests;

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tables_tests;

#[cfg(test)]
#[path = "diff_tests.rs"]
mod diff_tests;

#[cfg(test)]
#[path = "edge_tests.rs"]
mod edge_tests;
