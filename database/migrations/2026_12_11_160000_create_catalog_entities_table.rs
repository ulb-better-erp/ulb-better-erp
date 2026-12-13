//! Entities of the software catalog (#336, bundle `software-catalog`,
//! CAT-02): one row per Backstage entity, keyed by its complete reference
//! `kind:namespace/name` (lower case). The document is kept whole as
//! `jsonb`, unknown fields included; `source` names where it was read
//! (`demo`, later a GitLab project and path, #337). A new table; existing
//! data is not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("catalog_entities", |table| {
            table.id();
            // 3 parts of at most 63 characters each in Backstage's rule;
            // other kinds and owners are kept unchecked, so leave room.
            table.string("entity_ref").length(255).unique();
            table.string("kind").length(63);
            table.jsonb("document");
            table.string("source").length(255);
            table.timestamps();

            table.index(["source"]);
        })
        .await?;
    tx.query(
        "ALTER TABLE catalog_entities ADD CONSTRAINT catalog_entities_ref_lower \
         CHECK (entity_ref = lower(entity_ref) AND kind = lower(kind))",
    )
    .statement()
    .await?;
    Ok(())
}
