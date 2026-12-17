//! Requirements and their versions (#72, bundle `requirements`, ANF-01,
//! ANF-07, `okf/architecture/requirements.md`). New tables; existing data
//! is not touched. A requirement goes with its space; a version goes with
//! its requirement and is never updated. Accounts are disabled, never
//! deleted (#8), so the references to `users` restrict.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("requirements", |table| {
            table.id();
            table.foreign_id("space_id").references("spaces").cascade_on_delete();
            table.string("title").length(800);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            // The newest version's number; versions count from 1.
            table.integer("current_version");
            // The version the workflow released last (`requirements.release`).
            table.integer("released_version").nullable();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("requirement_versions", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            table.integer("number");
            table.string("title").length(800);
            // `ulb_bundle_requirements::Section` list.
            table.jsonb("sections");
            table.foreign_id("author_id").references("users").restrict_on_delete();
            table.timestamps();

            // One row per number: two editors saving at once get one
            // version and one `409`.
            table.unique(["requirement_id", "number"]);
        })
        .await?;
    Ok(())
}
