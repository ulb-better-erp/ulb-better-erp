//! The data class of a service (#368, DAC-01, DAC-02,
//! `okf/architecture/data-access.md`): the catalog field that governs the
//! data (bundled: `confidentiality_data`). Connections (#369) and BI
//! (#370) read it here and nowhere else; a service without a catalog entry
//! or without a value counts as V2, so nothing becomes public by omission.
//!
//! A change of the data class is announced to every [`DataClassListener`]
//! in the transaction that stores it, so a listener that fails (such as the
//! suspension of a connection, #369) rolls the change back.

use std::future::Future;
use std::pin::Pin;

use serde_json::{Map, Value};
use ulb_bundle_software_catalog::meta::Governs;
use ulb_core::InformationClass;
use ulb_core::zone::data_access::Source;

use super::meta;

/// The data class of the service `reference` (an entity reference such as
/// `component:default/opac`); V2 without an entry or a value.
///
/// # Errors
///
/// A database error.
pub async fn data_class(reference: &str) -> laravel::Result<InformationClass> {
    Ok(class_in(&meta::values_of(reference).await?))
}

/// The class of group `group` of the service `reference` (CLS-01: data or
/// KPIs; the KPI class is the data class unless set); V2 without an entry
/// or a value.
///
/// # Errors
///
/// A database error.
pub async fn class_of_group(reference: &str, group: Governs) -> laravel::Result<InformationClass> {
    Ok(meta::class_for(&meta::values_of(reference).await?, group))
}

/// The highest class of every class group of the service `reference`, and
/// of `given` values about to be stored (a write through a connection must
/// be cleared for all of them, CLS-01).
///
/// # Errors
///
/// A database error.
pub async fn highest_class(reference: &str, given: Option<&Map<String, Value>>) -> laravel::Result<InformationClass> {
    let stored = meta::values_of(reference).await?;
    let mut classes: Vec<&str> = meta::classes_of(&stored).into_iter().map(|view| view.class).collect();
    // A waiting class change (CLS-01.7) applies on approval: a write is
    // cleared for it too, so an approval over a door cannot carry a class
    // past the door's clearance.
    if let Some(waiting) = meta::waiting_classes(reference).await? {
        classes.extend(meta::classes_of(&waiting).into_iter().map(|view| view.class));
    }
    if let Some(given) = given {
        // An empty value removes the field, which then takes its default:
        // class it as the store will, not as text.
        let given: Map<String, Value> = given
            .iter()
            .filter(|(_, value)| {
                !matches!(value, Value::Null) && value.as_str().is_none_or(|text| !text.trim().is_empty())
            })
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        classes.extend(meta::classes_of(&given).into_iter().map(|view| view.class));
    }
    Ok(classes
        .into_iter()
        .filter_map(|label| label.parse().ok())
        .max()
        .unwrap_or_default())
}

/// The service `reference` as a source of a dataset (#370): its data class
/// and the unit whose clearance decides, its owning team; without one the
/// root, so only a clearance on the whole organisation reads it.
///
/// # Errors
///
/// A database error; `500` without an organisation.
pub async fn source(reference: &str, tree: &ulb_core::org::OrgTree) -> laravel::Result<Source> {
    source_in(&meta::values_of(reference).await?, tree)
}

/// [`source`] from the stored `values` of the service, for a list that
/// reads them all at once.
///
/// # Errors
///
/// `500` without an organisation.
pub fn source_in(values: &Map<String, Value>, tree: &ulb_core::org::OrgTree) -> laravel::Result<Source> {
    let owner = ulb_bundle_software_catalog::meta::owner_of(values)
        .filter(|unit| tree.contains(*unit))
        .or_else(|| tree.root())
        .ok_or_else(|| laravel::abort_with(500, "no organisation yet"))?;
    Ok(Source {
        class: class_in(values),
        owner,
    })
}

/// The service `reference` as a source of a dataset read only as
/// aggregates (CLS-01.4): as [`source`], with its KPI class.
///
/// # Errors
///
/// A database error; `500` without an organisation.
pub async fn kpi_source(reference: &str, tree: &ulb_core::org::OrgTree) -> laravel::Result<Source> {
    let mut found = source(reference, tree).await?;
    found.class = class_of_group(reference, Governs::Kpi).await?;
    Ok(found)
}

/// The data class in stored or checked `values`.
#[must_use]
pub fn class_in(values: &Map<String, Value>) -> InformationClass {
    meta::class_for(values, Governs::Data)
}

/// A change of a service's data class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataClassChanged {
    /// The entity reference of the service.
    pub reference: String,
    /// The class before (V2 when none was stored).
    pub before: InformationClass,
    /// The class after.
    pub after: InformationClass,
    /// The account that made the change.
    pub actor_id: u64,
}

/// What a listener returns; an error rolls the change back.
pub type ListenerFuture = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;

/// Something that reacts when a service's data class changes (#369: suspend
/// the connections the new class exceeds), registered with
/// `inventory::submit!` next to its code.
#[derive(Debug)]
pub struct DataClassListener {
    /// Key, such as `data_access.connections.suspend`.
    pub key: &'static str,
    /// The reaction.
    pub on_change: fn(DataClassChanged) -> ListenerFuture,
}

inventory::collect!(DataClassListener);

/// The change between `before` and `after`, when the data class differs.
#[must_use]
pub fn change(
    reference: &str,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
    actor_id: u64,
) -> Option<DataClassChanged> {
    let (before, after) = (class_in(before), class_in(after));
    (before != after).then(|| DataClassChanged {
        reference: reference.to_owned(),
        before,
        after,
        actor_id,
    })
}

/// Tells every listener, sorted by key, about `changed`.
///
/// # Errors
///
/// The first listener's error.
pub async fn announce(changed: &DataClassChanged) -> laravel::Result<()> {
    let mut listeners: Vec<&'static DataClassListener> = inventory::iter::<DataClassListener>.into_iter().collect();
    listeners.sort_by_key(|listener| listener.key);
    for listener in listeners {
        (listener.on_change)(changed.clone()).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn values(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn no_value_counts_as_v2_and_the_data_field_decides() {
        assert_eq!(class_in(&Map::new()), InformationClass::V2);
        assert_eq!(
            class_in(&values(
                json!({ "confidentiality_data": "V1", "confidentiality_code": "V3" })
            )),
            InformationClass::V1,
            "the data class, not the class of the code"
        );
        assert_eq!(
            class_in(&values(json!({ "confidentiality_data": "V4" }))),
            InformationClass::V4,
            "stored V4 is never accepted by the form; read, it stays the strictest"
        );
    }

    #[test]
    fn only_a_changed_data_class_is_a_change() {
        let v1 = values(json!({ "confidentiality_data": "V1", "confidentiality_code": "V1" }));
        let code_only = values(json!({ "confidentiality_data": "V1", "confidentiality_code": "V3" }));
        assert_eq!(change("component:default/a", &v1, &code_only, 7), None);
        assert_eq!(
            change("component:default/a", &Map::new(), &v1, 7),
            Some(DataClassChanged {
                reference: "component:default/a".to_owned(),
                before: InformationClass::V2,
                after: InformationClass::V1,
                actor_id: 7,
            })
        );
        assert_eq!(
            change(
                "component:default/a",
                &Map::new(),
                &values(json!({ "confidentiality_data": "V2" })),
                7
            ),
            None,
            "unset is V2"
        );
    }
}
