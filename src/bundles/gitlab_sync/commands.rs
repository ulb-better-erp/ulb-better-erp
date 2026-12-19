//! The operator's commands of `gitlab-sync` over REST and MCP (#18). All
//! need the root-only key [`MANAGE`]: the health check, the structure of
//! department, teams and projects as GitLab shows it, and the links of
//! organisation units to its groups. The rules are
//! `ulb_bundle_gitlab_sync::{health, structure}`.

use laravel::model::create;
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::json;
use ulb_bundle_gitlab_sync::health::{self, Health};
use ulb_bundle_gitlab_sync::structure::{self, Link, LinkError, Structure};

use super::models::GitLabGroupLink;
use super::settings::connect;
use super::{KEY, MANAGE};
use crate::models::User;
use crate::org::load_tree;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceFuture, SpaceOf, to_json};

/// `403` unless `user` holds [`MANAGE`] on the root unit.
pub async fn require_manage(user: &User) -> laravel::Result<()> {
    let tree = load_tree().await?;
    let root = tree
        .root()
        .ok_or_else(|| laravel::abort_with(403, "no organisation yet"))?;
    crate::roles::actor(user.id)
        .await?
        .require(&tree, MANAGE, root)
        .map_err(|error| crate::roles::refused(&error))
}

/// Every stored link, oldest first.
async fn stored() -> laravel::Result<Vec<GitLabGroupLink>> {
    GitLabGroupLink::query().order_by(GitLabGroupLink::id).get().await
}

/// Every stored link as the structure's rules take it.
///
/// # Errors
///
/// A database error.
pub async fn stored_links() -> laravel::Result<Vec<Link>> {
    Ok(links(&stored().await?))
}

fn links(rows: &[GitLabGroupLink]) -> Vec<Link> {
    rows.iter()
        .map(|row| Link {
            unit: row.org_unit_id,
            group: row.group_id,
        })
        .collect()
}

/// The structure from GitLab: `422` when GitLab is not (correctly)
/// configured, `502` when it does not answer as expected.
pub async fn fetch_structure() -> laravel::Result<Structure> {
    let (settings, http) = connect().map_err(|health| {
        let problem = health
            .problems
            .first()
            .cloned()
            .unwrap_or_else(|| "GitLab is not configured".to_owned());
        laravel::abort_with(422, problem)
    })?;
    structure::fetch(&http, &settings.root_group)
        .await
        .map_err(|failure| laravel::abort_with(502, failure.to_string()))
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.health", method: Method::Get, path: "/api/gitlab/health", status: 200,
        description: "The GitLab connection: configured or not, GitLab's version and edition, whether the token \
                      and the root group work, and what is wrong. Never the token. Needs gitlab_sync.manage at the root.",
        input_schema: || json!({ "type": "object" }),
        run: health_check,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.health", space: SpaceOf::Instance } }

/// The health check as the operator sees it, on every door alike.
pub async fn current_health() -> Health {
    match connect() {
        Ok((settings, http)) => health::check(&settings, &http).await,
        Err(health) => *health,
    }
}

fn health_check(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_manage(&call.user).await?;
        to_json(current_health().await)
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.structure", method: Method::Get, path: "/api/gitlab/structure", status: 200,
        description: "Department -> teams -> projects as GitLab shows them below the root group, with the linked \
                      organisation units and what does not fit. Needs gitlab_sync.manage at the root.",
        input_schema: || json!({ "type": "object" }),
        run: structure_show,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.structure", space: SpaceOf::Instance } }

fn structure_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_manage(&call.user).await?;
        let structure = fetch_structure().await?;
        // A link to a unit hidden from the caller does not exist for them.
        let hidden = crate::org::hidden_by_flag(call.user.id).await?;
        let mut links = links(&stored().await?);
        links.retain(|link| !hidden.contains(&link.unit));
        to_json(structure.with_links(&links))
    })
}

#[derive(Debug, Deserialize)]
struct LinkInput {
    org_unit_id: u64,
    group_id: u64,
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.links.store", method: Method::Post, path: "/api/gitlab/links", status: 201,
        description: "Links an organisation unit to a GitLab group: first the department's unit to the root group, \
                      then units below it to the root group's direct subgroups (teams). One link per unit and per \
                      group. Needs gitlab_sync.manage at the root.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "org_unit_id": { "type": "integer", "minimum": 1 },
                "group_id": { "type": "integer", "minimum": 1 },
            },
            "required": ["org_unit_id", "group_id"],
        }),
        run: link_store,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.links.store", space: SpaceOf::Object(unit_space) } }

/// Organisation units lie in no space; an unknown or hidden unit answers `404`.
fn unit_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        crate::org::require_unit(call.user.id, call.id("org_unit_id")?).await?;
        Ok(None)
    })
}

fn link_error(error: &LinkError) -> laravel::Error {
    let status = if matches!(error, LinkError::UnknownUnit(_)) {
        404
    } else {
        422
    };
    laravel::abort_with(status, error.to_string())
}

/// Stores `link` after checking it against GitLab's `structure` and the
/// links stored so far; the stored row.
///
/// # Errors
///
/// `404` for an unknown unit, `422` for a link the rules refuse; database
/// errors.
pub async fn store_link(structure: &Structure, link: Link) -> laravel::Result<GitLabGroupLink> {
    let tree = load_tree().await?;
    structure::check_link(&tree, &links(&stored().await?), structure, link).map_err(|error| link_error(&error))?;
    let (path, level) = if link.group == structure.department.group.id {
        (structure.department.group.full_path.clone(), "department")
    } else {
        let team = structure.teams.iter().find(|team| team.group.id == link.group);
        (
            team.map(|team| team.group.full_path.clone()).unwrap_or_default(),
            "team",
        )
    };
    create!(GitLabGroupLink {
        org_unit_id: link.unit,
        group_id: link.group,
        group_path: path,
        level: level
    })
    .await
}

fn link_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_manage(&call.user).await?;
        let input: LinkInput = call.input()?;
        let structure = fetch_structure().await?;
        let link = Link {
            unit: input.org_unit_id,
            group: input.group_id,
        };
        let row = store_link(&structure, link).await?;
        Ok(json!({
            "id": row.id,
            "org_unit_id": row.org_unit_id,
            "group_id": row.group_id,
            "group_path": row.group_path,
            "level": row.level,
        }))
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.links.destroy", method: Method::Delete, path: "/api/gitlab/links/{link_id}",
        status: 200,
        description: "Removes a link between an organisation unit and a GitLab group; the department's link only \
                      after the teams'. Needs gitlab_sync.manage at the root.",
        input_schema: || json!({
            "type": "object",
            "properties": { "link_id": { "type": "integer", "minimum": 1 } },
            "required": ["link_id"],
        }),
        run: link_destroy,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.links.destroy", space: SpaceOf::Object(link_space) } }

/// Links lie in no space; an unknown link answers `404`.
fn link_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let id = call.id("link_id")?;
        let link: Option<GitLabGroupLink> = GitLabGroupLink::find(id).await?;
        link.or_abort(404)?;
        Ok(None)
    })
}

fn link_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_manage(&call.user).await?;
        let id = call.id("link_id")?;
        let rows = stored().await?;
        let row = rows.iter().find(|row| row.id == id).or_abort(404)?;
        let link = Link {
            unit: row.org_unit_id,
            group: row.group_id,
        };
        structure::check_unlink(&links(&rows), link, row.level == "department").map_err(|error| link_error(&error))?;
        GitLabGroupLink::query()
            .filter(GitLabGroupLink::id.eq(id))
            .delete()
            .await?;
        Ok(json!({ "id": id, "deleted": true }))
    })
}
