//! Demo set `gitlab-sync`: the department and two teams linked to GitLab
//! groups of an invented instance, a few work items of the teams as if
//! pulled from there (#19), the pull's cursor, and the merge requests and
//! environments of the catalogue project as if read (#20). No GitLab is called;
//! the health check shows "not configured" until `GITLAB_URL` and its
//! token are set.

use laravel::model::create;

use crate::bundles::gitlab_sync::KEY;
use crate::bundles::gitlab_sync::delivery::touch;
use crate::bundles::gitlab_sync::models::{
    GitLabEnvironment, GitLabGroupLink, GitLabMergeRequest, GitLabPullCursor, WorkItem,
};
use crate::org::unit_by_ref;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Unit, GitLab group id, group path, level.
const LINKS: [(&str, u64, &str, &str); 3] = [
    ("Abteilung 1.1", 9001, "ulb-demo", "department"),
    ("Team 1.1.1", 9002, "ulb-demo/katalogdienste", "team"),
    ("Team 1.1.2", 9003, "ulb-demo/digitale-sammlungen", "team"),
];

/// Unit, GitLab project id, project path, issue id, iid, title, state.
const ITEMS: [(&str, u64, &str, u64, u64, &str, &str); 5] = [
    (
        "Team 1.1.1",
        9101,
        "ulb-demo/katalogdienste/katalog",
        91_001,
        1,
        "Katalogexport beschleunigen",
        "opened",
    ),
    (
        "Team 1.1.1",
        9101,
        "ulb-demo/katalogdienste/katalog",
        91_002,
        2,
        "Normdaten nachladen",
        "closed",
    ),
    // A second open item of the team, so a queue place of the board can be reordered (BRD-02).
    (
        "Team 1.1.1",
        9101,
        "ulb-demo/katalogdienste/katalog",
        91_005,
        3,
        "Dubletten zusammenführen",
        "opened",
    ),
    (
        "Team 1.1.2",
        9102,
        "ulb-demo/digitale-sammlungen/viewer",
        91_003,
        1,
        "Viewer für Handschriften",
        "opened",
    ),
    (
        "Team 1.1.2",
        9102,
        "ulb-demo/digitale-sammlungen/viewer",
        91_004,
        2,
        "Suchindex neu aufbauen",
        "opened",
    ),
];

/// Environments of the catalogue project 9101: id, name, state, tier, URL.
const ENVIRONMENTS: [(u64, &str, &str, &str, &str); 3] = [
    (
        9601,
        "staging",
        "available",
        "staging",
        "https://katalog-staging.example.test",
    ),
    (
        9602,
        "production",
        "available",
        "production",
        "https://katalog.example.test",
    ),
    (
        9603,
        "review/feature-katalogexport",
        "available",
        "development",
        "https://feature-katalogexport.katalog-review.example.test",
    ),
];

/// GitLab's time of the demo issues' last change.
const UPDATED: &str = "2026-11-20T08:00:00.000Z";

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-org"],
        description: "GitLab groups linked to the department and two teams, their work items",
        seed: seed_links,
    }
}

fn seed_links(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (unit, group_id, group_path, level) in LINKS {
            let unit = unit_by_ref(unit)
                .await?
                .map_err(|problem| laravel::abort_with(500, problem))?;
            let linked = GitLabGroupLink::query()
                .filter(GitLabGroupLink::org_unit_id.eq(unit.id))
                .count()
                .await?;
            if linked == 0 {
                create!(GitLabGroupLink {
                    org_unit_id: unit.id,
                    group_id: group_id,
                    group_path: group_path,
                    level: level
                })
                .await?;
            }
        }
        seed_items().await
    })
}

async fn seed_items() -> laravel::Result<()> {
    for (unit, project, path, issue, iid, title, state) in ITEMS {
        let unit = unit_by_ref(unit)
            .await?
            .map_err(|problem| laravel::abort_with(500, problem))?;
        let known = WorkItem::query()
            .filter(WorkItem::gitlab_issue_id.eq(issue))
            .count()
            .await?;
        if known == 0 {
            create!(WorkItem {
                org_unit_id: unit.id,
                gitlab_project_id: project,
                gitlab_issue_id: Some(issue),
                gitlab_iid: Some(iid),
                title: title,
                state: state,
                web_url: Some(format!("https://gitlab.example.test/{path}/-/issues/{iid}")),
                gitlab_updated_at: Some(UPDATED.to_owned()),
                sync_state: "synced"
            })
            .await?;
        }
    }
    let group = LINKS[0].1;
    let cursors = GitLabPullCursor::query()
        .filter(GitLabPullCursor::group_id.eq(group))
        .count()
        .await?;
    if cursors == 0 {
        create!(GitLabPullCursor {
            group_id: group,
            updated_after: UPDATED
        })
        .await?;
    }
    seed_delivery().await
}

/// The first catalogue item's merge request with a running pipeline, the
/// project's environments (one review app for that merge request) and
/// when both were read.
async fn seed_delivery() -> laravel::Result<()> {
    let (_, project, path, issue, ..) = ITEMS[0];
    let Some(item) = WorkItem::query()
        .filter(WorkItem::gitlab_issue_id.eq(issue))
        .first()
        .await?
    else {
        return Ok(());
    };
    let linked = GitLabMergeRequest::query()
        .filter(GitLabMergeRequest::work_item_id.eq(item.id))
        .count()
        .await?;
    if linked == 0 {
        create!(GitLabMergeRequest {
            work_item_id: item.id,
            project_id: project,
            merge_request_id: 97_001_u64,
            iid: 5_u64,
            title: "Katalogexport: Stapelverarbeitung",
            state: "opened",
            source_branch: "feature/Katalogexport",
            web_url: format!("https://gitlab.example.test/{path}/-/merge_requests/5"),
            pipeline_id: Some(98_001_u64),
            pipeline_status: Some("running".to_owned()),
            pipeline_web_url: Some(format!("https://gitlab.example.test/{path}/-/pipelines/98001"))
        })
        .await?;
        touch(&format!("item:{}", item.id), true).await?;
    }
    for (environment_id, name, state, tier, url) in ENVIRONMENTS {
        let known = GitLabEnvironment::query()
            .filter(GitLabEnvironment::environment_id.eq(environment_id))
            .count()
            .await?;
        if known == 0 {
            create!(GitLabEnvironment {
                project_id: project,
                environment_id: environment_id,
                name: name,
                state: state,
                tier: Some(tier.to_owned()),
                external_url: Some(url.to_owned())
            })
            .await?;
        }
    }
    touch(&format!("project:{project}"), true).await
}
