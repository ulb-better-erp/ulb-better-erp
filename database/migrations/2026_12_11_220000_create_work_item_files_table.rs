//! Files attached to a work item (#22, WI-08, `okf/architecture/work-items.md`):
//! the file itself is a row of `space_files` in the team's space (origin
//! `work-item`); this row says which work item it belongs to. New table;
//! existing data is not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("work_item_files", |table| {
            table.id();
            table.foreign_id("work_item_id").references("work_items").cascade_on_delete();
            table.foreign_id("space_file_id").references("space_files").cascade_on_delete();
            table.timestamps();

            // A file belongs to one work item.
            table.unique(["space_file_id"]);
            // The files of a work item, newest first.
            table.index(["work_item_id", "id"]);
        })
        .await?;
    Ok(())
}
