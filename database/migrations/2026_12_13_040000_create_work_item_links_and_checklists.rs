//! Links between work items and checklists of artifacts (#23, WI-04,
//! WI-05, `okf/architecture/work-items.md`). New tables; existing data is
//! not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("work_item_links", |table| {
            table.id();
            // `blocks`: from blocks to; `relates`: from < to.
            table.foreign_id("from_item_id").references("work_items").cascade_on_delete();
            table.foreign_id("to_item_id").references("work_items").cascade_on_delete();
            table.string("kind").length(16);
            table.timestamps();

            table.unique(["from_item_id", "to_item_id", "kind"]);
            table.index(["to_item_id"]);
        })
        .await?;
    tx.query(
        "ALTER TABLE work_item_links ADD CONSTRAINT work_item_links_kind \
         CHECK (kind IN ('blocks', 'relates') AND from_item_id <> to_item_id \
         AND (kind = 'blocks' OR from_item_id < to_item_id))",
    )
    .statement()
    .await?;
    tx.schema()
        .create("checklist_entries", |table| {
            table.id();
            // The artifact, such as WI-405: its type registers checklists.
            table.string("artifact_prefix").length(6);
            table.big_integer("artifact_number");
            table.integer("position");
            table.string("text").length(2000);
            table.boolean("done").default(false);
            table.timestamps();

            table.index(["artifact_prefix", "artifact_number", "position"]);
        })
        .await?;
    Ok(())
}
