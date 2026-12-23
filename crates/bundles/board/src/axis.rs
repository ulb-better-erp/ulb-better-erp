//! Columns from fields (#219, BRF-01, BRF-03, BRF-04): an axis is one
//! field or an ordered tuple of fields of the card source. Its columns are
//! derived from the options of the fields and the values the cards have,
//! deterministically, so two users and the tests see the same board.
//!
//! * Mode [`Mode::All`]: one field shows every option, then every other
//!   value a card has, then "Ohne Wert". A tuple shows only the tuples
//!   that occur (never the cross product).
//! * Mode [`Mode::Manual`]: the chosen subset in its order; a card with a
//!   value outside it is never hidden but stands in an added column marked
//!   "nicht ausgewählt".
//! * A multi-value field puts a card in every column of a value it has.

use std::collections::BTreeMap;

/// Most fields in one axis tuple.
pub const MAX_FIELDS: usize = 3;

/// Most columns of a derived axis (latency budget Q4).
pub const MAX_COLUMNS: usize = crate::MAX_COLUMNS;

/// Most conditions in a board filter.
pub const MAX_CONDITIONS: usize = 10;

/// The label of the column for an empty value.
pub const NO_VALUE: &str = "Ohne Wert";

/// One value of a field: its stored key and what the board writes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Value {
    /// The key, stable across renames.
    pub key: String,
    /// The label shown in the column header.
    pub label: String,
}

/// A column key: one value key per field of the axis, `None` for "Ohne Wert".
pub type Key = Vec<Option<String>>;

/// How an axis picks its columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Every option and every occurring value.
    All,
    /// The chosen keys, in this order.
    Manual(Vec<Key>),
}

/// A field as the axis sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The catalogue key.
    pub key: String,
    /// The options known without cards, in their order.
    pub options: Vec<Value>,
}

/// A derived column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Derived {
    /// One value key per field.
    pub key: Key,
    /// The labels joined with " · ".
    pub name: String,
    /// In the subset (always in mode all); an unselected column takes no drop.
    pub selected: bool,
}

/// Why an axis or a filter is refused. German: shown as it is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AxisError {
    /// No field or more than [`MAX_FIELDS`].
    #[error("Eine Spaltenachse hat 1 bis 3 Felder.")]
    FieldCount,
    /// A field not in the catalogue.
    #[error("Das Feld „{0}“ gibt es nicht.")]
    UnknownField(String),
    /// A field twice in one tuple.
    #[error("Das Feld „{0}“ steht zweimal in der Achse.")]
    DuplicateField(String),
    /// A subset key with the wrong number of values, or twice.
    #[error("Die Auswahl der Spalten passt nicht zu den Feldern der Achse.")]
    Subset,
    /// More columns than [`MAX_COLUMNS`].
    #[error("Das Board hätte {0} Spalten; erlaubt sind höchstens 100. Wählen Sie weniger Werte oder Felder.")]
    TooWide(usize),
    /// More filter conditions than [`MAX_CONDITIONS`].
    #[error("Ein Filter hat höchstens 10 Bedingungen.")]
    Filter,
}

/// Checks the fields of an axis against the catalogue `known` and the
/// subset of a manual mode.
///
/// # Errors
///
/// The first [`AxisError`] found.
pub fn check_axis(fields: &[String], mode: &Mode, known: &[&str]) -> Result<(), AxisError> {
    if fields.is_empty() || fields.len() > MAX_FIELDS {
        return Err(AxisError::FieldCount);
    }
    for (index, field) in fields.iter().enumerate() {
        if !known.contains(&field.as_str()) {
            return Err(AxisError::UnknownField(field.clone()));
        }
        if fields[..index].contains(field) {
            return Err(AxisError::DuplicateField(field.clone()));
        }
    }
    if let Mode::Manual(keys) = mode {
        if keys.len() > MAX_COLUMNS {
            return Err(AxisError::TooWide(keys.len()));
        }
        for (index, key) in keys.iter().enumerate() {
            if key.len() != fields.len() || keys[..index].contains(key) {
                return Err(AxisError::Subset);
            }
        }
    }
    Ok(())
}

/// The column keys of one card: the cross product of its values per field
/// (a multi-value field gives several), `None` where it has none.
#[must_use]
pub fn card_keys(values: &[Vec<String>]) -> Vec<Key> {
    let mut keys: Vec<Key> = vec![Vec::new()];
    for field in values {
        let choices: Vec<Option<String>> = if field.is_empty() {
            vec![None]
        } else {
            let mut unique: Vec<Option<String>> = Vec::new();
            for value in field {
                if !unique.contains(&Some(value.clone())) {
                    unique.push(Some(value.clone()));
                }
            }
            unique
        };
        keys = keys
            .into_iter()
            .flat_map(|key| {
                choices.iter().map(move |choice| {
                    let mut next = key.clone();
                    next.push(choice.clone());
                    next
                })
            })
            .collect();
    }
    keys
}

/// The name of a column key: the labels joined with " · ".
#[must_use]
pub fn name_of(key: &Key, labels: &[BTreeMap<String, String>]) -> String {
    key.iter()
        .enumerate()
        .map(|(index, value)| match value {
            None => NO_VALUE.to_owned(),
            Some(value) => labels
                .get(index)
                .and_then(|labels| labels.get(value))
                .cloned()
                .unwrap_or_else(|| value.clone()),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Checks that a definition gives at most [`MAX_COLUMNS`] columns.
///
/// # Errors
///
/// [`AxisError::TooWide`] with the number of columns.
pub const fn check_width(columns: usize) -> Result<(), AxisError> {
    if columns > MAX_COLUMNS {
        Err(AxisError::TooWide(columns))
    } else {
        Ok(())
    }
}

/// The columns of an axis over `fields` in `mode`, given the keys the
/// cards have (each card's [`card_keys`]) and the labels of the values
/// that occur (per field, key to label). Never cut: a board whose data
/// grew past [`MAX_COLUMNS`] after its definition still hides no card;
/// a new definition is checked with [`check_width`].
#[must_use]
pub fn derive(fields: &[Field], mode: &Mode, cards: &[Vec<Key>], labels: &[BTreeMap<String, String>]) -> Vec<Derived> {
    let mut keys: Vec<(Key, bool)> = Vec::new();
    let push = |key: Key, selected: bool, keys: &mut Vec<(Key, bool)>| {
        if !keys.iter().any(|(seen, _)| *seen == key) {
            keys.push((key, selected));
        }
    };
    let occurring: Vec<Key> = cards.iter().flatten().cloned().collect();
    match mode {
        Mode::Manual(subset) => {
            for key in subset {
                push(key.clone(), true, &mut keys);
            }
            let mut outside: Vec<Key> = occurring.into_iter().filter(|key| !subset.contains(key)).collect();
            outside.sort_by(key_order);
            for key in outside {
                push(key, false, &mut keys);
            }
        }
        Mode::All if fields.len() == 1 => {
            for option in &fields[0].options {
                push(vec![Some(option.key.clone())], true, &mut keys);
            }
            let mut rest: Vec<Key> = occurring.into_iter().filter(|key| key[0].is_some()).collect();
            rest.sort_by(key_order);
            for key in rest {
                push(key, true, &mut keys);
            }
            push(vec![None], true, &mut keys);
        }
        Mode::All => {
            let mut all = occurring;
            all.sort_by(|a, b| tuple_order(fields, a, b));
            for key in all {
                push(key, true, &mut keys);
            }
        }
    }
    keys.into_iter()
        .map(|(key, selected)| Derived {
            name: name_of(&key, labels),
            key,
            selected,
        })
        .collect()
}

/// Values in key order, "Ohne Wert" last.
fn key_order(a: &Key, b: &Key) -> std::cmp::Ordering {
    let rank = |key: &Key| {
        key.iter()
            .map(|value| (value.is_none(), value.clone()))
            .collect::<Vec<_>>()
    };
    rank(a).cmp(&rank(b))
}

/// Tuples by the option order of each field, then by key, "Ohne Wert" last.
fn tuple_order(fields: &[Field], a: &Key, b: &Key) -> std::cmp::Ordering {
    let rank = |key: &Key| {
        key.iter()
            .zip(fields)
            .map(|(value, field)| match value {
                None => (2, usize::MAX, String::new()),
                Some(value) => match field.options.iter().position(|option| option.key == *value) {
                    Some(position) => (0, position, String::new()),
                    None => (1, 0, value.clone()),
                },
            })
            .collect::<Vec<_>>()
    };
    rank(a).cmp(&rank(b))
}

/// Whether a card with `values` (per filtered field) passes a filter of
/// `conditions`: for each, one of its values is among the allowed keys
/// (`None` allows the empty value).
#[must_use]
pub fn passes(conditions: &[Vec<Option<String>>], values: &[Vec<String>]) -> bool {
    conditions.iter().zip(values).all(|(allowed, values)| {
        if values.is_empty() {
            allowed.contains(&None)
        } else {
            values.iter().any(|value| allowed.contains(&Some(value.clone())))
        }
    })
}

#[cfg(test)]
#[path = "axis_tests.rs"]
mod tests;
