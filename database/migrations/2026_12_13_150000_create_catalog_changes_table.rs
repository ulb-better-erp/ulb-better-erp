//! Changes of catalog entities asked for in the platform (#339, bundle
//! `software-catalog`, CAT-03): each becomes a merge request in the GitLab
//! project the entity was read from, through the outbox. One row per
//! change: the entity, the project, who asked, the edit as the form sent
//! it, and the merge request's state as GitLab reports it. A new table;
//! existing data is not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("catalog_changes", |table| {
            table.id();
            table.string("entity_ref").length(255).index();
            table.big_integer("gitlab_project_id");
            table.big_integer("requested_by").index();
            table.jsonb("edit");
            table.string("branch").length(100).nullable();
            table.string("state").length(20);
            table.big_integer("merge_request_iid").nullable();
            table.string("merge_request_url").length(500).nullable();
            table.text("problem").nullable();
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE catalog_changes ADD CONSTRAINT catalog_changes_state \
         CHECK (state IN ('pending', 'opened', 'merged', 'closed', 'failed'))",
    )
    .statement()
    .await?;
    Ok(())
}
