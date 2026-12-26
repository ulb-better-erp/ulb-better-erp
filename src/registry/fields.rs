//! The field catalogue (#219, BRF-01, `okf/requirements/flexible-boards.md`):
//! fields of work items that a board can use as a column axis or filter.
//! Bundles register a [`CardField`] next to their data, so the board reads
//! fields without depending on the bundles that own them.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

/// What a field read returns, later.
pub type FieldFuture<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// One value of a field: the stored key and its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldValue {
    /// Stable key, such as `opened` or a record's number.
    pub key: String,
    /// What the board shows.
    pub label: String,
}

/// The values of each work item by id.
pub type ItemValues = BTreeMap<u64, Vec<FieldValue>>;

/// Reads the values of the work items with the given ids.
pub type ValuesFn = for<'a> fn(&'a [u64]) -> FieldFuture<'a, ItemValues>;

/// A field of work items.
pub struct CardField {
    /// The bundle that owns the field.
    pub bundle: &'static str,
    /// The catalogue key, `<bundle>.<name>`.
    pub key: &'static str,
    /// The German label.
    pub label: &'static str,
    /// A work item may have several values (a card then stands in several columns).
    pub multi: bool,
    /// The values of each of the work items (by id); an item without a
    /// value may be missing.
    pub values: ValuesFn,
    /// The options known for team `team` without looking at cards, in order.
    pub options: fn(u64) -> FieldFuture<'static, Vec<FieldValue>>,
}

inventory::collect!(CardField);

/// Every registered field, by key.
#[must_use]
pub fn fields() -> Vec<&'static CardField> {
    let mut all: Vec<&'static CardField> = inventory::iter::<CardField>.into_iter().collect();
    all.sort_by_key(|field| field.key);
    all
}

/// The field with `key`.
#[must_use]
pub fn field(key: &str) -> Option<&'static CardField> {
    inventory::iter::<CardField>.into_iter().find(|field| field.key == key)
}
