//! Extra information on catalog entities (#338, bundle `software-catalog`,
//! CAT-04): the values of the fields the definition
//! `catalog-entity-meta` declares (information class, owning team,
//! stakeholders and whatever the department adds), one row per entity
//! reference, the values as one `jsonb`. Kept when the entity's file is
//! gone, so an entity read again finds them. A new table; existing data is
//! not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("catalog_entity_meta", |table| {
            table.id();
            table.string("entity_ref").length(255).unique();
            table.jsonb("field_values");
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE catalog_entity_meta ADD CONSTRAINT catalog_entity_meta_ref_lower \
         CHECK (entity_ref = lower(entity_ref))",
    )
    .statement()
    .await?;
    Ok(())
}
