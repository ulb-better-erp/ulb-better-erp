//! Class changes that wait for a second person (CLS-01.7, #706): a change
//! of a confidentiality class from or to V3 is stored here and applies only
//! when another holder of `software_catalog.manage` approves it. One open
//! request per entity; the requester's account restricts (accounts are
//! disabled, never deleted, #8).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("catalog_class_requests", |table| {
            table.id();
            table.string("entity_ref").length(255).unique();
            // The whole checked value set that applies on approval.
            table.jsonb("field_values");
            table.foreign_id("requested_by").references("users").restrict_on_delete();
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE catalog_class_requests ADD CONSTRAINT catalog_class_requests_ref_lower \
         CHECK (entity_ref = lower(entity_ref))",
    )
    .statement()
    .await?;
    Ok(())
}
