//! A board's definition (#219, BRF-01, BRF-03, BRF-04): an optional column
//! axis over fields of the field catalogue and an optional filter, stored
//! as JSON on the board and versioned in `board_definitions`. Reading a
//! board shapes its cards by it: the filter keeps cards out, the axis
//! derives the columns and the columns of each card.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ulb_bundle_board::axis::{self, Derived, Field, Key, Mode, Value};

use super::{Board, BoardColumn};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::fields::{self, FieldValue};

/// How an axis picks its columns, as stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModeKey {
    /// Every option and every occurring value.
    #[default]
    All,
    /// The chosen subset.
    Manual,
}

/// A column axis as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxisDef {
    /// Catalogue keys, one field or a tuple.
    pub fields: Vec<String>,
    #[serde(default)]
    pub mode: ModeKey,
    /// Mode manual: the chosen keys in order, one value (or `null`) per field.
    #[serde(default)]
    pub subset: Vec<Key>,
}

impl AxisDef {
    /// The rule's mode.
    #[must_use]
    pub fn mode(&self) -> Mode {
        match self.mode {
            ModeKey::All => Mode::All,
            ModeKey::Manual => Mode::Manual(self.subset.clone()),
        }
    }
}

/// A filter condition: the card has one of `values` in `field` (`null`: no value).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub field: String,
    pub values: Vec<Option<String>>,
}

/// A board definition: free columns when `axis` is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    #[serde(default)]
    pub axis: Option<AxisDef>,
    #[serde(default)]
    pub filter: Vec<Condition>,
}

/// The stored definition of `board`; a broken one reads as none.
#[must_use]
pub fn definition_of(board: &Board) -> Definition {
    board
        .definition
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

/// The cards of a board after its filter, and on an axis its columns and
/// the column keys of each card.
#[derive(Debug, Clone, Default)]
pub struct Shaped {
    /// The work items that pass the filter, newest first.
    pub items: Vec<WorkItem>,
    /// The derived columns, `None` for free columns.
    pub derived: Option<Vec<Derived>>,
    /// The keys of each card on the axis.
    pub keys: BTreeMap<u64, Vec<Key>>,
}

/// The value keys of each item, and the label of each key.
type Read = (BTreeMap<u64, Vec<String>>, BTreeMap<String, String>);

/// The values of `field` for `ids` by item, as key lists; an unknown field
/// (its bundle gone) gives none.
async fn values_of(field: &str, ids: &[u64]) -> laravel::Result<Read> {
    let Some(field) = fields::field(field) else {
        return Ok((BTreeMap::new(), BTreeMap::new()));
    };
    let read = (field.values)(ids).await?;
    let mut labels = BTreeMap::new();
    let keys = read
        .into_iter()
        .map(|(id, values)| {
            let keys = values
                .into_iter()
                .map(|FieldValue { key, label }| {
                    labels.insert(key.clone(), label);
                    key
                })
                .collect();
            (id, keys)
        })
        .collect();
    Ok((keys, labels))
}

/// The options of `field` for team `team`.
async fn options_of(field: &str, team: u64) -> laravel::Result<Vec<Value>> {
    let Some(field) = fields::field(field) else {
        return Ok(Vec::new());
    };
    Ok((field.options)(team)
        .await?
        .into_iter()
        .map(|FieldValue { key, label }| Value { key, label })
        .collect())
}

/// Shapes `items` of team `team` by `definition`.
///
/// # Errors
///
/// A database error of a field read.
pub async fn shape(definition: &Definition, team: u64, items: Vec<WorkItem>) -> laravel::Result<Shaped> {
    let ids: Vec<u64> = items.iter().map(|item| item.id).collect();
    let mut cache: BTreeMap<String, Read> = BTreeMap::new();
    let wanted = definition
        .filter
        .iter()
        .map(|condition| condition.field.clone())
        .chain(definition.axis.iter().flat_map(|axis| axis.fields.clone()));
    for field in wanted {
        if let std::collections::btree_map::Entry::Vacant(slot) = cache.entry(field.clone()) {
            let read = values_of(slot.key(), &ids).await?;
            slot.insert(read);
        }
    }
    let of = |field: &str, id: u64| -> Vec<String> {
        cache
            .get(field)
            .and_then(|(values, _)| values.get(&id))
            .cloned()
            .unwrap_or_default()
    };
    let conditions: Vec<Vec<Option<String>>> = definition
        .filter
        .iter()
        .map(|condition| condition.values.clone())
        .collect();
    let items: Vec<WorkItem> = items
        .into_iter()
        .filter(|item| {
            let values: Vec<Vec<String>> = definition
                .filter
                .iter()
                .map(|condition| of(&condition.field, item.id))
                .collect();
            axis::passes(&conditions, &values)
        })
        .collect();
    let Some(axis_def) = &definition.axis else {
        return Ok(Shaped {
            items,
            derived: None,
            keys: BTreeMap::new(),
        });
    };
    let mut fields = Vec::with_capacity(axis_def.fields.len());
    let mut labels = Vec::with_capacity(axis_def.fields.len());
    for field in &axis_def.fields {
        let options = options_of(field, team).await?;
        let mut known: BTreeMap<String, String> =
            cache.get(field).map(|(_, labels)| labels.clone()).unwrap_or_default();
        for option in &options {
            known.insert(option.key.clone(), option.label.clone());
        }
        labels.push(known);
        fields.push(Field {
            key: field.clone(),
            options,
        });
    }
    let keys: BTreeMap<u64, Vec<Key>> = items
        .iter()
        .map(|item| {
            let values: Vec<Vec<String>> = axis_def.fields.iter().map(|field| of(field, item.id)).collect();
            (item.id, axis::card_keys(&values))
        })
        .collect();
    let all: Vec<Vec<Key>> = keys.values().cloned().collect();
    let derived = axis::derive(&fields, &axis_def.mode(), &all, &labels);
    Ok(Shaped {
        items,
        derived: Some(derived),
        keys,
    })
}

/// The stored text of a column key.
#[must_use]
pub fn key_text(key: &Key) -> String {
    serde_json::to_string(key).unwrap_or_default()
}

/// Makes sure `board` has a column row for each of `derived`, named and
/// placed as derived; rows of keys no longer derived stay (with their WIP
/// limit) for when the value comes back. Returns the keys in board order.
///
/// # Errors
///
/// A database error.
pub async fn sync_columns(board: &Board, derived: &[Derived]) -> laravel::Result<Vec<String>> {
    let texts: Vec<String> = derived.iter().map(|column| key_text(&column.key)).collect();
    let stored: Vec<BoardColumn> = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .get()
        .await?;
    let (board_id, now) = (board.id.cast_signed(), laravel::now().timestamp());
    for ((position, column), text) in (0_i32..).zip(derived).zip(&texts) {
        match stored
            .iter()
            .find(|row| row.value_key.as_deref() == Some(text.as_str()))
        {
            // An unchanged row is not written: the update sets only what changed.
            Some(row) => {
                let mut row = row.clone();
                laravel::model::update!(row {
                    position: position,
                    name: column.name.clone()
                })
                .await?;
            }
            None => {
                let name = column.name.clone();
                laravel::db::query!(
                    "INSERT INTO board_columns (board_id, position, name, wip_limit, split, done, value_key,
                         created_at, updated_at)
                     VALUES ({board_id}, {position}, {name}, NULL, false, false, {text}, {now}, {now})
                     ON CONFLICT (board_id, value_key) WHERE value_key IS NOT NULL DO NOTHING"
                )
                .statement()
                .await?;
            }
        }
    }
    Ok(texts)
}
