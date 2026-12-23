//! Edits of an entity's extra information (#338) and the class change
//! that waits for a second person (CLS-01.7): what an edit answers.

use ulb_core::{Classified, InformationClass};

use super::models::{CatalogClassRequest, CatalogEntity, CatalogSource};
use super::{Shown, detail, find, meta};

/// A class change waiting for a second person: the checked values of the
/// extra information, intranet data like the entity; who asked is an
/// account id, named only to who sees them (CLS-01.7) [D].
impl Classified for CatalogClassRequest {
    const CLASS: InformationClass = InformationClass::V2;
}

/// What an edit answers: the entity as shown, or that this zone no longer
/// shows it (its new class is not admitted here, such as V3 in zone N).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(untagged)]
pub enum Updated {
    Shown(Box<Shown>),
    Hidden {
        r#ref: String,
        hidden: bool,
        reason: String,
    },
}

/// Replaces the extra information of an entity (#338): see [`meta::update`].
///
/// # Errors
///
/// `404` for an entity the catalog does not hold; as [`meta::update`].
pub async fn update_meta(
    editor_id: u64,
    kind: &str,
    namespace: &str,
    name: &str,
    input: &serde_json::Map<String, serde_json::Value>,
) -> laravel::Result<Updated> {
    let (entity, _) = find(kind, namespace, name).await?;
    let reference = entity.reference.to_string();
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await?;
    let source = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    meta::update(editor_id, &reference, source.as_ref(), input).await?;
    shown_after_change(editor_id, &reference, kind, namespace, name).await
}

/// The entity after a change of its extra information: hidden when this
/// zone no longer admits its entry.
async fn shown_after_change(
    editor_id: u64,
    reference: &str,
    kind: &str,
    namespace: &str,
    name: &str,
) -> laravel::Result<Updated> {
    let reference = reference.to_owned();
    let values = meta::values_of(&reference).await?;
    if !meta::admitted(Some(&values)) {
        let class = meta::class_for(&values, ulb_bundle_software_catalog::meta::Governs::Entry);
        return Ok(Updated::Hidden {
            reason: format!(
                "zone {} does not admit the entry's confidentiality class {class}: the entity is no longer shown here",
                crate::zones::ZONE
            ),
            r#ref: reference,
            hidden: true,
        });
    }
    Ok(Updated::Shown(Box::new(
        detail(editor_id, kind, namespace, name).await?,
    )))
}

/// Approves or withdraws the class change that waits for a second person
/// (CLS-01.7) of an entity, and shows the entity as
/// [`update_meta`] does.
///
/// # Errors
///
/// `404` for an entity the catalog does not hold; as [`meta::approve`] and
/// [`meta::withdraw`].
pub async fn decide_class_request(
    user_id: u64,
    kind: &str,
    namespace: &str,
    name: &str,
    approve: bool,
) -> laravel::Result<Updated> {
    let (entity, _) = find(kind, namespace, name).await?;
    let reference = entity.reference.to_string();
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await?;
    let source = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    if approve {
        meta::approve(user_id, &reference, source.as_ref()).await?;
    } else {
        meta::withdraw(user_id, &reference, source.as_ref()).await?;
    }
    shown_after_change(user_id, &reference, kind, namespace, name).await
}
