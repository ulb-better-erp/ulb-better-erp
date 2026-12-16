//! Phases with decision points (#91, bundle `service-catalog`, SVC-03,
//! SVC-04): the sub-column of a draft in its phase ("in Arbeit" or
//! "bereit") and who wrote it (the four-eyes rule of its approvals). Existing
//! drafts start "in Arbeit"; their creator counts as a writer.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE services ADD COLUMN step varchar(8) NOT NULL DEFAULT 'working', \
         ADD CONSTRAINT services_step_known CHECK (step IN ('working', 'ready')), \
         ADD CONSTRAINT services_operated_works CHECK (phase <> 'operate' OR step = 'working')",
    )
    .statement()
    .await?;
    tx.schema()
        .create("service_writers", |table| {
            table.id();
            table.foreign_id("service_id").references("services").cascade_on_delete();
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table.timestamps();
            table.unique(["service_id", "user_id"]);
        })
        .await?;
    tx.query(
        "INSERT INTO service_writers (service_id, user_id, created_at, updated_at) \
         SELECT id, created_by, created_at, updated_at FROM services WHERE created_by IS NOT NULL",
    )
    .statement()
    .await?;
    Ok(())
}
