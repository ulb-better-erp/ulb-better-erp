//! The project of a service draft (SLC-09.5, #709): from phase 2 on a
//! draft links one space, whose board follows it; a space carries one
//! draft at most. The link goes with the draft or the space.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("service_projects", |table| {
            table.id();
            table.foreign_id("service_id").references("services").cascade_on_delete();
            table.foreign_id("space_id").references("spaces").cascade_on_delete();
            table.foreign_id("linked_by").references("users").restrict_on_delete();
            table.timestamps();

            table.unique(["service_id"]);
            table.unique(["space_id"]);
        })
        .await?;
    Ok(())
}
