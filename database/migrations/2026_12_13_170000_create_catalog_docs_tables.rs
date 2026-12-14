//! TechDocs of catalog entities (#340, bundle `software-catalog`, CAT-01):
//! what the catalog read from GitLab to show an entity's docs. Sites: the
//! file list of a docs folder (paths and blob ids) and when it was read,
//! one row per project and folder. Blobs: the content of a page or picture
//! by its blob id (a blob id never changes its content), base64. A cache:
//! rows can be deleted at any time. New tables; existing data is not
//! touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("catalog_doc_sites", |table| {
            table.id();
            table.big_integer("gitlab_project_id");
            table.string("dir").length(255);
            table.jsonb("files");
            table.timestamp("read_at");
            table.timestamps();
            table.unique(["gitlab_project_id", "dir"]);
        })
        .await?;
    tx.schema()
        .create("catalog_doc_blobs", |table| {
            table.id();
            table.string("blob_id").length(64).unique();
            table.text("content_base64");
            table.timestamps();
        })
        .await?;
    Ok(())
}
