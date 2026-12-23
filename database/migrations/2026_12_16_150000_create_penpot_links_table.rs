//! Links from requirements to Penpot designs (#79, bundle `penpot-link`,
//! ANF-10, `okf/architecture/requirements.md`). New table; existing data is
//! not touched. A link goes with its requirement; its preview is a file of
//! the requirement's space and goes with it. Accounts are disabled, never
//! deleted (#8), so the reference to `users` restricts.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("penpot_links", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            table.string("url").length(4000);
            // Penpot's file ID: one link per design and requirement.
            table.string("file_id").length(36);
            table.string("title").length(800);
            table.foreign_id("preview_file_id").nullable().references("space_files").null_on_delete();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();

            table.unique(["requirement_id", "file_id"]);
        })
        .await?;
    Ok(())
}
