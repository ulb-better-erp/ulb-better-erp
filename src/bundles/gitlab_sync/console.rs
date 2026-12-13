//! The operator's console of `gitlab-sync`: `gitlab:health`, the same
//! check as the command `gitlab_sync.health` (#18), and `gitlab:link`, which
//! links an organisation unit to a GitLab group like
//! `gitlab_sync.links.store` (#35), for an operator without a browser.

use laravel::console::{Console, command};

// The bundle's demo set (`okf/ops/demo-and-maintenance.md`). Declared here
// and not in `mod.rs`, which the open slice #19 changes: no shared line.
#[path = "demo.rs"]
mod demo;
use ulb_bundle_gitlab_sync::health::State;

use super::commands::{current_health, fetch_structure, store_link};
use super::models::GitLabGroupLink;
use super::settings::connect;
use crate::org::unit_by_ref;

/// Check the GitLab connection: settings, token, version, edition, root group.
#[command("gitlab:health")]
pub async fn gitlab_health(console: &mut Console) -> laravel::Result<u8> {
    let health = current_health().await;
    let place = health.url.as_deref().unwrap_or("-");
    let version = health.version.as_deref().unwrap_or("-");
    let line = format!("GitLab {place} (version {version}): {:?}", health.state);
    for problem in &health.problems {
        console.warn(problem.clone());
    }
    match health.state {
        State::Ok => console.success(line),
        State::NotConfigured => {
            console.info("GitLab is not configured (GITLAB_URL, GITLAB_TOKEN_FILE, GITLAB_ROOT_GROUP).")
        }
        State::Degraded | State::Failing | State::Misconfigured => console.error(line),
    }
    Ok(u8::from(!matches!(health.state, State::Ok | State::NotConfigured)))
}

/// Link an organisation unit to a GitLab group. Checked against GitLab like
/// `gitlab_sync.links.store` when GitLab is configured; before that (an
/// instance set up ahead of its GitLab, the demo, the browser tests) the
/// link is stored as given and the health check shows it as a problem if
/// GitLab later disagrees.
#[command("gitlab:link")]
pub async fn gitlab_link(
    /// The unit: id or its exact, unique name.
    unit: String,
    /// The GitLab group's id.
    group_id: u64,
    /// The group's full path, such as `ulb/it/web` (used only without GitLab).
    #[arg(long)]
    path: Option<String>,
    /// The group is the root group (the department), not a team group (used only without GitLab).
    #[arg(long)]
    department: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let unit = match unit_by_ref(&unit).await? {
        Ok(unit) => unit,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    let link = ulb_bundle_gitlab_sync::structure::Link {
        unit: unit.id,
        group: group_id,
    };
    let stored = if connect().is_ok() {
        match fetch_structure().await {
            Ok(structure) => store_link(&structure, link).await,
            Err(error) => Err(error),
        }
    } else {
        let Some(path) = path else {
            console.error("GitLab is not configured: give the group's path with --path.");
            return Ok(1);
        };
        let same = GitLabGroupLink::query()
            .filter(GitLabGroupLink::org_unit_id.eq(unit.id) & GitLabGroupLink::group_id.eq(group_id))
            .first()
            .await?;
        if same.is_some() {
            console.info(format!(
                "Unit `{}` is linked to GitLab group {group_id} already.",
                unit.name
            ));
            return Ok(0);
        }
        console.warn("GitLab is not configured: the link is stored unchecked.");
        laravel::model::create!(GitLabGroupLink {
            org_unit_id: unit.id,
            group_id: group_id,
            group_path: path,
            level: if department { "department" } else { "team" }
        })
        .await
    };
    match stored {
        Ok(row) => {
            console.success(format!(
                "Unit `{}` linked to GitLab group {} `{}` ({}).",
                unit.name, row.group_id, row.group_path, row.level
            ));
            Ok(0)
        }
        Err(error) => {
            console.error(error.to_string());
            Ok(1)
        }
    }
}
