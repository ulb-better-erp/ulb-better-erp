//! Pipelines of the BI platform and their versions (#421, PIPE-03, PIPE-09,
//! PIPE-10, `okf/architecture/bi-pipelines.md`). New tables, empty:
//! pipelines come from an import, the console or the demo set, never from a
//! migration. Versions are append-only: a trigger refuses every UPDATE,
//! DELETE and TRUNCATE, and the runtime role holds only SELECT and INSERT
//! on them (`okf/ops/database-roles.md`). Accounts are disabled, never
//! deleted (#8), so the references to `users` restrict.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_pipelines", |table| {
            table.id();
            table.string("key").length(64).unique();
            table.string("title").length(200);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("bi_pipeline_versions", |table| {
            table.id();
            table.foreign_id("pipeline_id").references("bi_pipelines").restrict_on_delete();
            table.big_integer("number");
            // The canonical file, its spec `ulb-pipeline/1` and the catalog
            // services of its source nodes, as saved.
            table.text("text");
            table.jsonb("spec");
            table.jsonb("sources");
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("saved_at");
            table.unique(["pipeline_id", "number"]);
        })
        .await?;
    for statement in [
        "CREATE FUNCTION bi_pipeline_versions_append_only() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN RAISE EXCEPTION 'bi_pipeline_versions is append-only' USING ERRCODE = 'restrict_violation'; END $$",
        "CREATE TRIGGER bi_pipeline_versions_no_change BEFORE UPDATE OR DELETE ON bi_pipeline_versions \
         FOR EACH ROW EXECUTE FUNCTION bi_pipeline_versions_append_only()",
        "CREATE TRIGGER bi_pipeline_versions_no_truncate BEFORE TRUNCATE ON bi_pipeline_versions \
         FOR EACH STATEMENT EXECUTE FUNCTION bi_pipeline_versions_append_only()",
        "REVOKE UPDATE, DELETE, TRUNCATE ON bi_pipeline_versions FROM ulb_runtime",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
