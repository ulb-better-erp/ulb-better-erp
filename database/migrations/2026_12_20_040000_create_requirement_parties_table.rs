//! The parties of a requirement (#76, bundles `requirements` and
//! `stakeholder-portal`, STK-02, STK-05, `okf/architecture/requirements.md`).
//! A new table; existing data is not touched. A writer names accounts as a
//! requirement's stakeholders or its product owner; they read it like its
//! submitter. A row goes with its requirement; accounts are disabled, never
//! deleted (#8), so the reference to `users` restricts.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("requirement_parties", |table| {
            table.id();
            table.foreign_id("requirement_id").references("requirements").cascade_on_delete();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            // `stakeholder` or `product_owner`.
            table.string("role").length(20);
            table.foreign_id("named_by").references("users").restrict_on_delete();
            table.timestamps();

            table.unique(["requirement_id", "user_id", "role"]);
            table.index(["user_id"]);
        })
        .await?;
    Ok(())
}
