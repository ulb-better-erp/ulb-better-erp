//! Strategy and OKR per organisation unit (#98, bundle `strategy-okr`,
//! STR-01, STR-03 to STR-06, `okf/architecture/strategy-okr.md`). New
//! tables; existing data is not touched.
//!
//! * `okr_objectives`: an objective of one unit for one period (`2027`,
//!   `2027-H1`, `2027-Q3`), optionally contributing to an objective of a
//!   unit above (`contributes_to`; a deleted target leaves it standing on
//!   its own).
//! * `okr_key_results`: how an objective is measured, from a baseline to a
//!   target; the values in thousandths, so equal values compare exactly.
//! * `okr_measures`: what the unit's head derives below an objective.
//! * `okr_releases`: the release of a unit's OKR for a period by the unit
//!   above; any later change deletes the row.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("okr_objectives", |table| {
            table.id();
            table.foreign_id("org_unit_id").references("org_units").cascade_on_delete();
            table.string("period").length(16);
            table.string("title").length(255);
            table.text("description");
            table.foreign_id("contributes_to").nullable().references("okr_objectives").null_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.foreign_id("updated_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["org_unit_id", "period"]);
        })
        .await?;
    tx.schema()
        .create("okr_key_results", |table| {
            table.id();
            table.foreign_id("objective_id").references("okr_objectives").cascade_on_delete();
            table.string("title").length(255);
            table.string("unit").length(40);
            table.big_integer("baseline_milli");
            table.big_integer("target_milli");
            table.big_integer("current_milli").nullable();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.foreign_id("updated_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["objective_id"]);
        })
        .await?;
    tx.schema()
        .create("okr_measures", |table| {
            table.id();
            table.foreign_id("objective_id").references("okr_objectives").cascade_on_delete();
            table.string("title").length(255);
            table.text("description");
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["objective_id"]);
        })
        .await?;
    tx.schema()
        .create("okr_releases", |table| {
            table.id();
            table.foreign_id("org_unit_id").references("org_units").cascade_on_delete();
            table.string("period").length(16);
            table.foreign_id("released_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["org_unit_id", "period"]);
        })
        .await?;
    Ok(())
}
