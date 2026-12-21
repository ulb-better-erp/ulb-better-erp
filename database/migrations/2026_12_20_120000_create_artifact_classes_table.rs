//! The confidentiality class of each ERP artefact (CLS-02, #707): one row
//! per artefact ID (`REQ-12`, `TK-3`) with its class, the default it was
//! created with (lowering below it needs four eyes, CLS-02.7) and the
//! catalog service it names. An artefact without a row is V2, the class its
//! type had before.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("artifact_classes", |table| {
            table.id();
            table.string("artifact_prefix").length(16);
            table.big_integer("artifact_number");
            // The space whose team owns the artefact: its clearance decides.
            table.foreign_id("space_id").references("spaces").cascade_on_delete();
            table.string("class").length(2);
            table.string("default_class").length(2);
            // The catalog service the artefact names, lower case.
            table.string("service_ref").length(255).nullable();
            table.timestamps();
            table.unique(["artifact_prefix", "artifact_number"]);
        })
        .await?;
    tx.query(
        "ALTER TABLE artifact_classes ADD CONSTRAINT artifact_classes_classes \
         CHECK (class IN ('V1', 'V2', 'V3') AND default_class IN ('V1', 'V2', 'V3'))",
    )
    .statement()
    .await?;
    Ok(())
}
