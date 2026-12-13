//! The one information class of a catalog entity becomes three
//! confidentiality classes (Vertraulichkeitsklassen), one each for the
//! service's data, software code and documentation (owner's correction of
//! #338, 2026-12-13). Every stored `information_class` is copied to the
//! three new fields, which keeps what each zone shows, and then removed;
//! values without one get nothing (the default V2 applies on reading).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "UPDATE catalog_entity_meta SET field_values = (field_values - 'information_class') || \
         jsonb_build_object('confidentiality_data', field_values->'information_class', \
         'confidentiality_code', field_values->'information_class', \
         'confidentiality_docs', field_values->'information_class') \
         WHERE field_values ? 'information_class'",
    )
    .statement()
    .await?;
    Ok(())
}
