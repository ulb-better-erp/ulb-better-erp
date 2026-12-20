//! Pipelines in a GitLab repository (#424, PIPE-13): the path of the file a
//! pipeline was imported from (`bi_pipelines.git_path`, set means Git-linked)
//! the commit a version was imported at (`bi_pipeline_versions.git_commit`)
//! and the newest Git commit processed for a pipeline
//! (`bi_pipelines.git_seen`, the staleness reference of #424 review 4, F1).
//! All are empty for every existing row. The append-only trigger of the versions stays: the column is written
//! with the INSERT of the version.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE bi_pipelines ADD COLUMN git_path text NULL",
        "ALTER TABLE bi_pipelines ADD COLUMN git_seen text NULL",
        "ALTER TABLE bi_pipeline_versions ADD COLUMN git_commit text NULL",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
