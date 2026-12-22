//! Idea intakes of the service catalog (SLC-09.3, #709): a unit that owns
//! services opens one to take service ideas from anyone in the library; a
//! submitted idea becomes a draft in phase 1 with its submitter as
//! stakeholder and the opener as product owner. One per unit; it goes
//! with its unit. Accounts are disabled, never deleted (#8).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("service_idea_intakes", |table| {
            table.id();
            table.foreign_id("owner_unit_id").references("org_units").cascade_on_delete();
            table.string("name").length(80);
            table.foreign_id("opened_by").references("users").restrict_on_delete();
            table.boolean("open").default(true);
            table.timestamps();

            table.unique(["owner_unit_id"]);
        })
        .await?;
    Ok(())
}
