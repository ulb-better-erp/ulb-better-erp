//! The chain of a requirement (#73, bundle `requirements`, ANF-02, ANF-03,
//! `okf/architecture/requirements.md`). New tables; existing data is not
//! touched. A section links work items; the stage last seen per section
//! tells the stage job what changed, and the feedback it sent is kept for
//! the requirement's readers. Everything goes with its requirement, a link
//! also with its work item. Accounts are disabled, never deleted (#8), so
//! the reference to `users` restricts.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("requirement_section_items", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            // A section's stable key, such as `2.1`.
            table.string("section_key").length(40);
            table.foreign_id("work_item_id").references("work_items").cascade_on_delete();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();

            table.unique(["requirement_id", "section_key", "work_item_id"]);
        })
        .await?;
    tx.schema()
        .create("requirement_section_stages", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            table.string("section_key").length(40);
            table.string("stage").length(20);
            table.timestamps();

            table.unique(["requirement_id", "section_key"]);
        })
        .await?;
    tx.schema()
        .create("requirement_feedback", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            table.string("section_key").length(40);
            table.string("stage").length(20);
            table.string("text").length(1200);
            table.timestamps();

            table.index(["requirement_id"]);
        })
        .await?;
    Ok(())
}
