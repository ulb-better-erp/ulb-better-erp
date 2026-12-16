//! What the metrics of a service are computed from (#107, bundle
//! `metrics-reports`, KPI-01, `okf/architecture/metrics-reports.md`). New
//! tables; existing data is not touched. Copies of what GitLab shows,
//! refreshed every hour; times in milliseconds since the epoch, as GitLab's
//! time stamps are read (`ulb_bundle_gitlab_sync::items::millis`):
//!
//! * `metrics_projects`: one row per GitLab project read (its path, as a
//!   catalog entity names it): where the next
//!   read of its deployments starts (`deployed_after_ms`), when it was last
//!   read and why the last read failed, if it did.
//! * `metrics_deployments`: successful deployments to production, with the
//!   merge times of the merge requests each one shipped.
//! * `metrics_incidents`: incidents with their open and close times.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("metrics_projects", |table| {
            table.id();
            table.big_integer("gitlab_project_id").unique();
            table.string("path").length(255);
            table.big_integer("deployed_after_ms").nullable();
            table.big_integer("changed_after_ms").nullable();
            table.timestamp("read_at").nullable();
            table.text("problem").nullable();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("metrics_deployments", |table| {
            table.id();
            table.big_integer("gitlab_project_id");
            table.big_integer("deployment_id").unique();
            table.string("environment").length(255);
            table.big_integer("finished_ms");
            table.jsonb("merged_ms");
            table.timestamps();

            table.index(["gitlab_project_id", "finished_ms"]);
        })
        .await?;
    tx.schema()
        .create("metrics_incidents", |table| {
            table.id();
            table.big_integer("gitlab_project_id");
            table.big_integer("incident_id").unique();
            table.big_integer("opened_ms");
            table.big_integer("closed_ms").nullable();
            table.timestamps();

            table.index(["gitlab_project_id"]);
        })
        .await?;
    Ok(())
}
