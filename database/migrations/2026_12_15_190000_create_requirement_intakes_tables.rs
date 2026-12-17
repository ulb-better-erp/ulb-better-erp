//! Submissions by stakeholders (#74, bundle `requirements`, ANF-11,
//! `okf/architecture/requirements.md`). New tables; existing data is not
//! touched. An intake is a space's door for accounts outside its team; a
//! submission names the requirement it made and who submitted it.
//! Accounts are disabled, never deleted (#8), so the reference to `users`
//! restricts.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("requirement_intakes", |table| {
            table.id();
            table.foreign_id("space_id").references("spaces").cascade_on_delete();
            // The name submitters see instead of the space's.
            table.string("name").length(400);
            table.boolean("open");
            table.timestamps();

            // One intake per space.
            table.unique(["space_id"]);
        })
        .await?;
    tx.schema()
        .create("requirement_submissions", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            table.foreign_id("intake_id").references("requirement_intakes").cascade_on_delete();
            table.foreign_id("submitted_by").references("users").restrict_on_delete();
            table.timestamps();

            // One submission per requirement.
            table.unique(["requirement_id"]);
        })
        .await?;
    Ok(())
}
