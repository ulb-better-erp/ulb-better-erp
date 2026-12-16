//! The internal service catalog (#92, bundle `service-catalog`, SVC-02,
//! SVC-06): one row per service draft, the values of the core data set 2.4
//! as one `jsonb` keyed by the data set's API labels, its phase of service
//! engineering and the unit that looks after it. A new table; existing data
//! is not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("services", |table| {
            table.id();
            table.foreign_id("owner_unit_id").references("org_units").restrict_on_delete();
            table.string("phase").length(16).default("idea");
            table.string("retirement").length(16).nullable();
            table.jsonb("field_values");
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE services ADD CONSTRAINT services_phase_known \
         CHECK (phase IN ('idea', 'concretise', 'design', 'implement', 'operate')), \
         ADD CONSTRAINT services_retirement_known \
         CHECK (retirement IS NULL OR (phase = 'operate' AND retirement IN ('announced', 'retired')))",
    )
    .statement()
    .await?;
    Ok(())
}
