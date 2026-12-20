//! Dashboards of the BI platform (#413, BI-10, BI-13, BI-14,
//! `okf/architecture/bi-platform.md`). New tables, empty.
//!
//! * `bi_dashboards`: one per dashboard, in a space; its title follows the
//!   latest version. A space with dashboards cannot be deleted (restrict),
//!   since the versions are kept.
//! * `bi_dashboard_versions`: append-only like `artifact_events`. A
//!   trigger refuses every UPDATE, DELETE and TRUNCATE, and the runtime role
//!   holds only SELECT and INSERT, so a saved version never changes and
//!   nobody hides who built what (B18). `author_id` has no foreign key: the
//!   history outlives an account.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_dashboards", |table| {
            table.id();
            table.foreign_id("space_id").references("spaces").restrict_on_delete();
            table.string("title").length(200);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();
            table.index(["space_id"]);
        })
        .await?;
    tx.schema()
        .create("bi_dashboard_versions", |table| {
            table.id();
            table.foreign_id("dashboard_id").references("bi_dashboards").restrict_on_delete();
            table.integer("number");
            table.jsonb("spec");
            table.big_integer("author_id");
            // builder, chat, file or restore
            table.string("origin").length(16);
            table.timestamp("created_at");
            table.unique(["dashboard_id", "number"]);
        })
        .await?;
    for statement in [
        "CREATE FUNCTION bi_dashboard_versions_append_only() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN RAISE EXCEPTION 'bi_dashboard_versions is append-only' USING ERRCODE = 'restrict_violation'; END $$",
        "CREATE TRIGGER bi_dashboard_versions_no_change BEFORE UPDATE OR DELETE ON bi_dashboard_versions \
         FOR EACH ROW EXECUTE FUNCTION bi_dashboard_versions_append_only()",
        "CREATE TRIGGER bi_dashboard_versions_no_truncate BEFORE TRUNCATE ON bi_dashboard_versions \
         FOR EACH STATEMENT EXECUTE FUNCTION bi_dashboard_versions_append_only()",
        "REVOKE UPDATE, DELETE, TRUNCATE ON bi_dashboard_versions FROM ulb_runtime",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
