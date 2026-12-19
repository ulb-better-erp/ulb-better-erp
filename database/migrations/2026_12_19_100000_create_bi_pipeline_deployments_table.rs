//! Deployments of pipeline versions (#376, PIPE-05, PIPE-10.2,
//! `okf/architecture/bi-pipelines.md`). A new table, empty: deployments come
//! from the deploy command or the demo set, never from a migration. A
//! pipeline's deployed version is its latest deployment. Append-only like
//! the versions: a trigger refuses every UPDATE, DELETE and TRUNCATE, and
//! the runtime role holds only SELECT and INSERT (`okf/ops/database-roles.md`).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_pipeline_deployments", |table| {
            table.id();
            table.foreign_id("pipeline_id").references("bi_pipelines").restrict_on_delete();
            table.foreign_id("version_id").references("bi_pipeline_versions").restrict_on_delete();
            table.foreign_id("deployed_by").references("users").restrict_on_delete();
            table.timestamp("deployed_at");
            table.index(["pipeline_id"]);
        })
        .await?;
    for statement in [
        "CREATE FUNCTION bi_pipeline_deployments_append_only() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN RAISE EXCEPTION 'bi_pipeline_deployments is append-only' USING ERRCODE = 'restrict_violation'; END $$",
        "CREATE TRIGGER bi_pipeline_deployments_no_change BEFORE UPDATE OR DELETE ON bi_pipeline_deployments \
         FOR EACH ROW EXECUTE FUNCTION bi_pipeline_deployments_append_only()",
        "CREATE TRIGGER bi_pipeline_deployments_no_truncate BEFORE TRUNCATE ON bi_pipeline_deployments \
         FOR EACH STATEMENT EXECUTE FUNCTION bi_pipeline_deployments_append_only()",
        "REVOKE UPDATE, DELETE, TRUNCATE ON bi_pipeline_deployments FROM ulb_runtime",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
