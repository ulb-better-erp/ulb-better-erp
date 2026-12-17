//! Check-ins, work items of measures and the roadmap of the bundle
//! `strategy-okr` (#99, STR-08 to STR-10,
//! `okf/architecture/strategy-okr.md`). New tables and a nullable column;
//! existing measures stay unplanned.
//!
//! * `okr_check_ins`: a value reached of a key result with the team's
//!   note; the key result keeps the latest as `current_milli`.
//! * `okr_measure_items`: the work items of a measure, shown only as counts.
//! * `okr_measures.quarter`: the quarter a measure is planned for (`2027-Q2`).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("okr_check_ins", |table| {
            table.id();
            table.foreign_id("key_result_id").references("okr_key_results").cascade_on_delete();
            table.big_integer("value_milli");
            table.text("note");
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["key_result_id"]);
        })
        .await?;
    tx.schema()
        .create("okr_measure_items", |table| {
            table.id();
            table.foreign_id("measure_id").references("okr_measures").cascade_on_delete();
            table.foreign_id("work_item_id").references("work_items").cascade_on_delete();
            table.timestamps();

            table.unique(["measure_id", "work_item_id"]);
        })
        .await?;
    tx.schema()
        .alter("okr_measures", |table| {
            table.string("quarter").length(16).nullable();
        })
        .await?;
    Ok(())
}
