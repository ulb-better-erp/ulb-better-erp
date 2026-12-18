//! Released reports of the metrics (#108, bundle `metrics-reports`, KPI-04,
//! KPI-05, `okf/architecture/metrics-reports.md`). A new table; existing
//! data is not touched.
//!
//! * `metrics_reports`: the report of one unit for a half year or a year,
//!   frozen when its head released it: the services with their metrics as
//!   of that day (`services`, JSON). One per unit and period.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("metrics_reports", |table| {
            table.id();
            table.foreign_id("org_unit_id").references("org_units").cascade_on_delete();
            table.string("period").length(16);
            table.jsonb("services");
            table.foreign_id("released_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["org_unit_id", "period"]);
        })
        .await?;
    Ok(())
}
