//! The record as the API sends it (SVC-02) and who may read it (SVC-10).
//!
//! The keys are the data set's API labels in the table's order; every label
//! is present, an empty field as `null`, so that a consumer sees the whole
//! shape. `id` and `realizationStatus` come from the platform.
//!
//! Visibility (element 1.2), mapped onto the platform [V]: the catalog is for
//! the library only, so nobody outside it reads any entry.
//!
//! * `privat`: members of the same institution as the team that looks after
//!   the service, as the data set says (`OrgTree::can_see`: the owning
//!   unit's domain, units above it, shares);
//! * `lokal`: every signed-in account that belongs to a unit of the library;
//! * `öffentlich`: also integrations through the API (an API token), such as
//!   the intranet's own interface for members of the university.
//!
//! Internal fields (`maintainer`, "interne Information") never leave the
//! platform: the integration view leaves them out.

use serde_json::{Map, Value};

use crate::data_set::{Definition, FieldType, is_empty};
use crate::phase::{Phase, Retirement, status};

/// The visibility of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Visibility {
    Private,
    Local,
    Public,
}

impl Visibility {
    /// The visibility of the data set's value (`privat`, `lokal`,
    /// `öffentlich`); a missing or unknown value counts as `privat`.
    #[must_use]
    pub fn of(values: &Map<String, Value>) -> Self {
        match values.get(VISIBILITY).and_then(Value::as_str) {
            Some("lokal") => Self::Local,
            Some("öffentlich") => Self::Public,
            _ => Self::Private,
        }
    }

    /// The data set's word for it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Private => "privat",
            Self::Local => "lokal",
            Self::Public => "öffentlich",
        }
    }
}

/// The API label of the visibility.
pub const VISIBILITY: &str = "visibilityLevel";

/// The API label of the status.
pub const STATUS: &str = "realizationStatus";

/// The API label of the id.
pub const ID: &str = "id";

/// Who reads an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// A member of the institution of the team that looks after the service.
    Institution,
    /// Another signed-in account that belongs to a unit.
    Member,
    /// A signed-in account in no unit: not known as a member of the library.
    Outsider,
    /// An integration with an API token.
    Integration,
}

/// Whether `reader` may read an entry of `visibility`.
#[must_use]
pub const fn may_read(visibility: Visibility, reader: Reader) -> bool {
    match reader {
        Reader::Institution => true,
        Reader::Member => !matches!(visibility, Visibility::Private),
        Reader::Integration => matches!(visibility, Visibility::Public),
        Reader::Outsider => false,
    }
}

/// The record of a service as the API sends it to `reader`.
///
/// # Errors
///
/// A retirement of a service that is not operated yet.
pub fn record(
    definition: &Definition,
    id: &str,
    values: &Map<String, Value>,
    phase: Phase,
    retirement: Option<Retirement>,
    reader: Reader,
) -> Result<Map<String, Value>, String> {
    let status = status(phase, retirement)?;
    let mut out = Map::new();
    for field in &definition.fields {
        if field.internal && reader == Reader::Integration {
            continue;
        }
        let value = match (field.key.as_str(), &field.kind) {
            (ID, FieldType::Auto) => Value::String(id.to_owned()),
            (STATUS, FieldType::Auto) => Value::String(status.to_owned()),
            _ => values
                .get(&field.key)
                .filter(|value| !is_empty(value))
                .cloned()
                .unwrap_or(Value::Null),
        };
        out.insert(field.key.clone(), value);
    }
    Ok(out)
}
