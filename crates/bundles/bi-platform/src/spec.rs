//! The dashboard spec `ulb-dashboard/1` (#413, BI-10): the one format every
//! author writes, the chat, the manual builder and the certified files
//! (`okf/architecture/bi-platform.md`). A spec names only models, measures
//! and dimensions of the semantic layer; nothing in it is SQL. [`validate`]
//! reports every rule a spec breaks at once, each with its path and the
//! fix, so a person or a model repairs it in one round. [`schema`] is the
//! JSON Schema agents read; the rules it cannot say are here.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::query::{self, QueryError, TileQuery};
use crate::semantic::Model;

/// The format's name and version.
pub const SPEC: &str = "ulb-dashboard/1";

/// Most tiles of one dashboard.
pub const MAX_TILES: usize = 24;

/// Most dashboard filters.
pub const MAX_DASHBOARD_FILTERS: usize = 10;

/// Longest title of a dashboard or a tile.
pub const MAX_TITLE: usize = 200;

/// A refusal: path and fix (the same shape as a query's).
pub type SpecError = QueryError;

fn refuse(path: impl Into<String>, rule: impl Into<String>) -> SpecError {
    SpecError {
        path: path.into(),
        rule: rule.into(),
    }
}

/// A chart kind and the encodings it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Kpi,
    Line,
    Area,
    Bar,
    StackedBar,
    Scatter,
    Pie,
    Table,
    Heatmap,
}

impl Kind {
    /// Every kind with its key.
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::Kpi, "kpi"),
        (Self::Line, "line"),
        (Self::Area, "area"),
        (Self::Bar, "bar"),
        (Self::StackedBar, "stacked_bar"),
        (Self::Scatter, "scatter"),
        (Self::Pie, "pie"),
        (Self::Table, "table"),
        (Self::Heatmap, "heatmap"),
    ];

    /// The kind named `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, name)| *name == key).map(|(kind, _)| *kind)
    }

    /// Its key.
    #[must_use]
    pub fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(kind, _)| *kind == self)
            .map_or("", |(_, name)| name)
    }
}

/// What an encoding may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Not allowed.
    None,
    /// A measure.
    Measure,
    /// A dimension.
    Dimension,
    /// `time` (the query has a grain).
    Time,
    /// A dimension or `time`.
    Category,
}

impl Slot {
    const fn what(self) -> &'static str {
        match self {
            Self::None => "nothing",
            Self::Measure => "a measure of the query",
            Self::Dimension => "a dimension of the query",
            Self::Time => "`time` (set time.grain in the query)",
            Self::Category => "a dimension of the query or `time`",
        }
    }
}

/// `(x, y, color)` of a kind, and whether each is required.
const fn slots(kind: Kind) -> [(Slot, bool); 3] {
    match kind {
        Kind::Kpi => [(Slot::None, false), (Slot::Measure, true), (Slot::None, false)],
        Kind::Line | Kind::Area => [(Slot::Time, true), (Slot::Measure, true), (Slot::Dimension, false)],
        Kind::Bar => [(Slot::Category, true), (Slot::Measure, true), (Slot::Dimension, false)],
        Kind::StackedBar => [(Slot::Category, true), (Slot::Measure, true), (Slot::Dimension, true)],
        Kind::Scatter => [(Slot::Measure, true), (Slot::Measure, true), (Slot::Dimension, false)],
        Kind::Pie => [(Slot::None, false), (Slot::Measure, true), (Slot::Dimension, true)],
        Kind::Table => [(Slot::None, false), (Slot::None, false), (Slot::None, false)],
        Kind::Heatmap => [(Slot::Category, true), (Slot::Dimension, true), (Slot::Measure, true)],
    }
}

/// The chart block of a tile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chart {
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// A checked tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub id: String,
    pub title: String,
    pub query: TileQuery,
    pub chart: Chart,
}

/// A filter of the whole dashboard on `model.dimension`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardFilter {
    pub model: String,
    pub dimension: String,
    pub default: Option<String>,
}

/// A checked spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub title: String,
    pub filters: Vec<DashboardFilter>,
    pub tiles: Vec<Tile>,
}

impl Spec {
    /// The models the tiles and filters name, each once.
    #[must_use]
    pub fn models(&self) -> BTreeSet<String> {
        self.tiles
            .iter()
            .map(|tile| tile.query.model.clone())
            .chain(self.filters.iter().map(|filter| filter.model.clone()))
            .collect()
    }
}

/// The models a stored spec names, read without validating it (an old
/// version may no longer validate, and still must not show a model the
/// viewer may not see).
#[must_use]
pub fn models_named(spec: &Value) -> BTreeSet<String> {
    let tiles = spec["tiles"].as_array().into_iter().flatten();
    let filters = spec["filters"].as_array().into_iter().flatten();
    tiles
        .filter_map(|tile| tile["query"]["model"].as_str().map(str::to_owned))
        .chain(filters.filter_map(|filter| {
            filter["dimension"]
                .as_str()
                .and_then(|name| name.split_once('.'))
                .map(|(model, _)| model.to_owned())
        }))
        .collect()
}

fn title(value: Option<&Value>, path: &str, errors: &mut Vec<SpecError>) -> String {
    match value.and_then(Value::as_str).map(str::trim) {
        Some(text) if !text.is_empty() && text.chars().count() <= MAX_TITLE && !text.chars().any(char::is_control) => {
            text.to_owned()
        }
        _ => {
            errors.push(refuse(
                path,
                format!("a text of 1 to {MAX_TITLE} characters without control characters"),
            ));
            String::new()
        }
    }
}

fn unknown_keys(object: &Map<String, Value>, allowed: &[&str], path: &str, errors: &mut Vec<SpecError>) {
    for key in object.keys().filter(|key| !allowed.contains(&key.as_str())) {
        let at = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        errors.push(refuse(at, format!("unknown key; allowed are {}", allowed.join(", "))));
    }
}

fn chart(value: Option<&Value>, query: &TileQuery, path: &str, errors: &mut Vec<SpecError>) -> Option<Chart> {
    let Some(object) = value.and_then(Value::as_object) else {
        errors.push(refuse(path, "an object with kind and the encodings x, y, color"));
        return None;
    };
    unknown_keys(object, &["kind", "x", "y", "color"], path, errors);
    let Some(kind) = object.get("kind").and_then(Value::as_str).and_then(Kind::parse) else {
        let kinds: Vec<&str> = Kind::ALL.iter().map(|(_, name)| *name).collect();
        errors.push(refuse(format!("{path}.kind"), format!("one of {}", kinds.join(", "))));
        return None;
    };
    let mut encoded = BTreeSet::new();
    let mut chart = Chart {
        kind,
        x: None,
        y: None,
        color: None,
    };
    for ((name, (slot, required)), target) in
        ["x", "y", "color"]
            .into_iter()
            .zip(slots(kind))
            .zip([&mut chart.x, &mut chart.y, &mut chart.color])
    {
        let at = format!("{path}.{name}");
        match object.get(name) {
            None | Some(Value::Null) if required => {
                errors.push(refuse(at, format!("a {} needs {name}: {}", kind.key(), slot.what())));
            }
            None | Some(Value::Null) => {}
            Some(value) => {
                let field = value.as_str().unwrap_or_default();
                if fits(slot, field, query) {
                    encoded.insert(field.to_owned());
                    *target = Some(field.to_owned());
                } else {
                    errors.push(refuse(
                        at,
                        format!("a {} takes {} here, not `{field}`", kind.key(), slot.what()),
                    ));
                }
            }
        }
    }
    if kind != Kind::Table {
        undrawn(query, &encoded, path, errors);
    }
    Some(chart)
}

/// Every dimension and the time of the query must be drawn, so each row
/// is one mark.
fn undrawn(query: &TileQuery, encoded: &BTreeSet<String>, path: &str, errors: &mut Vec<SpecError>) {
    for dimension in query
        .dimensions
        .iter()
        .filter(|dimension| !encoded.contains(*dimension))
    {
        errors.push(refuse(
            path,
            format!("dimension `{dimension}` of the query is not drawn; encode it or drop it from the query"),
        ));
    }
    if query.grain.is_some() && !encoded.contains("time") {
        errors.push(refuse(
            path,
            "the query groups by time; encode `time` or drop time.grain",
        ));
    }
}

fn fits(slot: Slot, field: &str, query: &TileQuery) -> bool {
    let measure = query.measures.iter().any(|name| name == field);
    let dimension = query.dimensions.iter().any(|name| name == field);
    let time = field == "time" && query.grain.is_some();
    match slot {
        Slot::None => false,
        Slot::Measure => measure,
        Slot::Dimension => dimension,
        Slot::Time => time,
        Slot::Category => dimension || time,
    }
}

fn tile<'m>(
    value: &Value,
    path: &str,
    model: &impl Fn(&str) -> Option<&'m Model>,
    errors: &mut Vec<SpecError>,
) -> Option<Tile> {
    let Some(object) = value.as_object() else {
        errors.push(refuse(path, "a tile object with id, title, query, chart"));
        return None;
    };
    unknown_keys(object, &["id", "title", "query", "chart"], path, errors);
    let id = object.get("id").and_then(Value::as_str).unwrap_or_default();
    if !crate::semantic::is_ident(id) || id.len() > 32 {
        errors.push(refuse(
            format!("{path}.id"),
            "snake_case, 1 to 32 characters, such as t1",
        ));
    }
    let title = title(object.get("title"), &format!("{path}.title"), errors);
    let input = object.get("query").and_then(Value::as_object);
    let name = input
        .and_then(|input| input.get("model"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(found) = model(name) else {
        errors.push(refuse(
            format!("{path}.query.model"),
            format!("no model `{name}`; bi_platform.models.index lists the models you may use"),
        ));
        return None;
    };
    let query = match query::check(found, input.unwrap_or(&Map::new())) {
        Ok(query) => query,
        Err(error) => {
            errors.push(refuse(format!("{path}.query.{}", error.path), error.rule));
            return None;
        }
    };
    let chart = chart(object.get("chart"), &query, &format!("{path}.chart"), errors)?;
    Some(Tile {
        id: id.to_owned(),
        title,
        query,
        chart,
    })
}

fn filters<'m>(
    value: Option<&Value>,
    model: &impl Fn(&str) -> Option<&'m Model>,
    errors: &mut Vec<SpecError>,
) -> Vec<DashboardFilter> {
    let Some(value) = value else {
        return Vec::new();
    };
    let Some(list) = value.as_array().filter(|list| list.len() <= MAX_DASHBOARD_FILTERS) else {
        errors.push(refuse(
            "filters",
            format!("a list of at most {MAX_DASHBOARD_FILTERS} filters"),
        ));
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, entry) in list.iter().enumerate() {
        let path = format!("filters[{index}]");
        let Some(object) = entry.as_object() else {
            errors.push(refuse(path, "an object with dimension and default"));
            continue;
        };
        unknown_keys(object, &["dimension", "default"], &path, errors);
        let named = object.get("dimension").and_then(Value::as_str).unwrap_or_default();
        let found = named
            .split_once('.')
            .filter(|(name, dimension)| model(name).is_some_and(|model| model.dimensions.contains_key(*dimension)));
        let Some((name, dimension)) = found else {
            errors.push(refuse(
                format!("{path}.dimension"),
                format!("`model.dimension` of a model you may use, not `{named}`"),
            ));
            continue;
        };
        let default = match object.get("default") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) if text.chars().count() <= query::MAX_VALUE => Some(text.clone()),
            Some(_) => {
                errors.push(refuse(format!("{path}.default"), "null or a text value"));
                continue;
            }
        };
        out.push(DashboardFilter {
            model: name.to_owned(),
            dimension: dimension.to_owned(),
            default,
        });
    }
    out
}

/// Checks `value` as a spec; `model` answers the models the author may
/// use (a hidden model is a missing one).
///
/// # Errors
///
/// Every rule the spec breaks, each with path and fix.
pub fn validate<'m>(value: &Value, model: impl Fn(&str) -> Option<&'m Model>) -> Result<Spec, Vec<SpecError>> {
    let mut errors = Vec::new();
    let Some(object) = value.as_object() else {
        return Err(vec![refuse(
            "",
            "a JSON object; bi_platform.spec.schema gives its schema",
        )]);
    };
    unknown_keys(object, &["spec", "title", "filters", "tiles"], "", &mut errors);
    if object.get("spec").and_then(Value::as_str) != Some(SPEC) {
        errors.push(refuse("spec", format!("must be `{SPEC}`")));
    }
    let title = title(object.get("title"), "title", &mut errors);
    let filters = filters(object.get("filters"), &model, &mut errors);
    let mut tiles = Vec::new();
    match object.get("tiles").and_then(Value::as_array) {
        Some(list) if (1..=MAX_TILES).contains(&list.len()) => {
            let mut ids = BTreeMap::new();
            for (index, entry) in list.iter().enumerate() {
                let path = format!("tiles[{index}]");
                if let Some(id) = entry.get("id").and_then(Value::as_str)
                    && let Some(first) = ids.insert(id.to_owned(), index)
                {
                    errors.push(refuse(
                        format!("{path}.id"),
                        format!("`{id}` is already the id of tiles[{first}]"),
                    ));
                }
                tiles.extend(tile(entry, &path, &model, &mut errors));
            }
        }
        _ => errors.push(refuse("tiles", format!("a list of 1 to {MAX_TILES} tiles"))),
    }
    if errors.is_empty() {
        Ok(Spec { title, filters, tiles })
    } else {
        Err(errors)
    }
}

/// A change between two versions of a spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// `title`, `filters`, or `tiles.<id>` with `.title`, `.query`,
    /// `.chart` for a changed part of a tile.
    pub path: String,
    /// `added`, `removed` or `changed`.
    pub kind: &'static str,
}

fn tiles_by_id(spec: &Value) -> BTreeMap<String, &Value> {
    spec["tiles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tile| tile["id"].as_str().map(|id| (id.to_owned(), tile)))
        .collect()
}

/// What changed from `old` to `new`, read without validating either; tiles
/// are matched by id.
#[must_use]
pub fn diff(old: &Value, new: &Value) -> Vec<Change> {
    let mut changes = Vec::new();
    for key in ["title", "filters"] {
        if old[key] != new[key] {
            changes.push(Change {
                path: key.to_owned(),
                kind: "changed",
            });
        }
    }
    let (before, after) = (tiles_by_id(old), tiles_by_id(new));
    for (id, tile) in &before {
        match after.get(id) {
            None => changes.push(Change {
                path: format!("tiles.{id}"),
                kind: "removed",
            }),
            Some(other) => {
                for part in ["title", "query", "chart"] {
                    if tile[part] != other[part] {
                        changes.push(Change {
                            path: format!("tiles.{id}.{part}"),
                            kind: "changed",
                        });
                    }
                }
            }
        }
    }
    for id in after.keys().filter(|id| !before.contains_key(*id)) {
        changes.push(Change {
            path: format!("tiles.{id}"),
            kind: "added",
        });
    }
    changes
}

fn tile_schema() -> Value {
    let kinds: Vec<&str> = Kind::ALL.iter().map(|(_, name)| *name).collect();
    let field = json!({ "type": "string", "description": "A measure or dimension of the tile's query, or time" });
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "pattern": "^[a-z][a-z0-9_]{0,31}$" },
            "title": { "type": "string", "minLength": 1, "maxLength": MAX_TITLE },
            "query": query::schema(),
            "chart": {
                "type": "object",
                "properties": { "kind": { "enum": kinds }, "x": field, "y": field, "color": field },
                "required": ["kind"],
                "additionalProperties": false
            }
        },
        "required": ["id", "title", "query", "chart"],
        "additionalProperties": false
    })
}

/// The JSON Schema of `ulb-dashboard/1` (draft 2020-12), served at
/// `/api/bi/spec-schema`.
#[must_use]
pub fn schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://ulb-better-erp/schemas/ulb-dashboard-1.json",
        "title": SPEC,
        "description": "A dashboard of the BI platform. Names only models, measures and dimensions of the semantic \
            layer (bi_platform.models.index); nothing is SQL. Encodings: kpi y; line/area x=time, y, color?; \
            bar x, y, color?; stacked_bar x, y, color; scatter x, y measures, color?; pie y, color; table none; \
            heatmap x, y dimension, color measure. Every dimension of a query is drawn.",
        "type": "object",
        "properties": {
            "spec": { "const": SPEC },
            "title": { "type": "string", "minLength": 1, "maxLength": MAX_TITLE },
            "filters": {
                "type": "array", "maxItems": MAX_DASHBOARD_FILTERS,
                "items": {
                    "type": "object",
                    "properties": {
                        "dimension": { "type": "string", "description": "model.dimension" },
                        "default": { "type": ["string", "null"] }
                    },
                    "required": ["dimension"],
                    "additionalProperties": false
                }
            },
            "tiles": { "type": "array", "minItems": 1, "maxItems": MAX_TILES, "items": tile_schema() }
        },
        "required": ["spec", "title", "tiles"],
        "additionalProperties": false
    })
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
