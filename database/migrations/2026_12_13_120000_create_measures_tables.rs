//! Measures across teams (#24, WI-09, `okf/architecture/work-items.md`):
//! one measure, one work item per team. New tables; existing data is not
//! touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("measures", |table| {
            table.id();
            table.string("title").length(200);
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("measure_parts", |table| {
            table.id();
            table.foreign_id("measure_id").references("measures").cascade_on_delete();
            // A work item is part of at most one measure.
            table.foreign_id("work_item_id").references("work_items").cascade_on_delete();
            // The work item's team, copied so the database keeps one part per team.
            table.big_integer("org_unit_id");
            // The team's forecast, YYYY-MM-DD.
            table.string("forecast_on").length(10).nullable();
            table.timestamps();

            table.unique(["work_item_id"]);
            table.unique(["measure_id", "org_unit_id"]);
        })
        .await?;
    tx.query(
        "ALTER TABLE measure_parts ADD CONSTRAINT measure_parts_forecast_day \
         CHECK (forecast_on IS NULL OR forecast_on ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}$')",
    )
    .statement()
    .await?;
    Ok(())
}
