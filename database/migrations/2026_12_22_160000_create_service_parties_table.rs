//! The persons of a service draft (SLC-09.1, SLC-09.2, #709,
//! `okf/requirements/slc/SLC-09.md`): its product owner, project lead and
//! the experts of each decision point, beside the record so the register
//! names no person. A row goes with its draft; accounts are disabled, never
//! deleted (#8), so the reference to `users` restricts. Every draft so far
//! gets its creator as product owner.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("service_parties", |table| {
            table.id();
            table.foreign_id("service_id").references("services").cascade_on_delete();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            // `product_owner`, `project_lead` or `expert`.
            table.string("role").length(16);
            // The decision point of an expert, 1 to 4; 0 for the others.
            table.integer("point").default(0);
            table.timestamps();

            table.unique(["service_id", "role", "point", "user_id"]);
            table.index(["user_id"]);
        })
        .await?;
    tx.query(
        "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
         SELECT id, created_by, 'product_owner', 0, created_at, updated_at FROM services WHERE created_by IS NOT NULL",
    )
    .statement()
    .await?;
    Ok(())
}
