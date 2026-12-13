//! Sources of the software catalog (#337, bundle `software-catalog`,
//! CAT-02): one row per place entities are read from: a GitLab project's
//! `catalog-info.yaml` (`gitlab:<project id>`) or the demo set. A new
//! table; existing data is not touched.
//!
//! * `state`: `read` (the entities are current), `missing` (the file is
//!   gone), `broken` (it no longer reads), `gone` (the project is no
//!   longer in a linked team). In every state but `read` the source's
//!   entities stay, as orphans (Backstage's rule), and the page says why
//!   (`problem`).
//! * `blob_id`: the blob read last; an unchanged blob is not read again.
//! * `refused`: the documents the file refused, one sentence each.
//! * `conflicts`: references the file declares that another source holds
//!   already (the first stays).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("catalog_sources", |table| {
            table.id();
            table.string("source").length(255).unique();
            table.big_integer("gitlab_project_id").nullable().unique();
            table.big_integer("org_unit_id").nullable();
            table.string("path").length(255);
            table.string("web_url").length(2048).nullable();
            table.string("state").length(16);
            table.string("blob_id").length(64).nullable();
            table.text("problem").nullable();
            table.jsonb("refused");
            table.jsonb("conflicts");
            table.timestamp("checked_at");
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE catalog_sources ADD CONSTRAINT catalog_sources_state \
         CHECK (state IN ('read', 'missing', 'broken', 'gone'))",
    )
    .statement()
    .await?;
    Ok(())
}
