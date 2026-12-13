//! The pages of the bundle `workflows`: the list with the bindings
//! `/workflows`, the editor of one workflow `/workflows/{workflow_id}` and
//! the state of one document `/workflows/documents/{artifact}`. They read
//! with the same functions as the commands; every change goes through the
//! commands (`resources/js/http/command.ts`), so the page has no door of
//! its own.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;
use ulb_bundle_workflows::{MAX_COMMENT_CHARS, MAX_LABEL_CHARS};

use super::commands::{no_space_of_workflow, space_of_artifact};
use super::{KEY, bindings, conditions, document, hooks, index, may_manage, show};
use crate::models::User;
use crate::registry::{NavEntry, SpaceOf, ViewParam, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/workflows", label: "Workflows", icon: "flow" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/workflows",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", list);
                route.get("/documents/{artifact}", state);
                route.get("/{workflow_id}", editor);
            });
        },
        params: &[
            ViewParam { name: "workflow_id", space: SpaceOf::Object(no_space_of_workflow) },
            ViewParam { name: "artifact", space: SpaceOf::Object(space_of_artifact) },
        ],
    }
}

#[laravel::query]
pub struct VersionQuery {
    pub version: Option<u64>,
}

/// The permission keys, hook conditions and hooks a definition may name,
/// for the editor.
fn vocabulary() -> serde_json::Value {
    let permissions: Vec<&str> = crate::roles::permissions().iter().map(|entry| entry.key).collect();
    let conditions: Vec<serde_json::Value> = conditions()
        .iter()
        .map(|condition| json!({ "key": condition.key, "description": condition.description }))
        .collect();
    let hooks: Vec<serde_json::Value> = hooks()
        .iter()
        .map(|hook| json!({ "key": hook.key, "description": hook.description }))
        .collect();
    json!({ "permissions": permissions, "conditions": conditions, "hooks": hooks, "max_label": MAX_LABEL_CHARS })
}

/// `GET /workflows`: every workflow and every artifact type's binding.
async fn list(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "workflows/Index",
        props! {
            workflows => index().await?,
            bindings => bindings().await?,
            can_manage => may_manage(user.id).await?,
            max_label => MAX_LABEL_CHARS,
        },
    ))
}

/// `GET /workflows/{workflow_id}`: one workflow with its newest version,
/// or `?version=`, and the editor for the next version.
async fn editor(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
    Query(query): Query<VersionQuery>,
) -> laravel::Result<Page> {
    let workflow_id = params
        .get("workflow_id")
        .and_then(|raw| raw.parse().ok())
        .or_abort(404)?;
    Ok(inertia::render(
        "workflows/Show",
        props! {
            workflow => show(workflow_id, query.version).await?,
            can_manage => may_manage(user.id).await?,
            vocabulary => vocabulary(),
        },
    ))
}

/// `GET /workflows/documents/{artifact}`: the state of a document, the
/// transitions the viewer may start and its history.
async fn state(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let artifact = params.get("artifact").or_abort(404)?;
    Ok(inertia::render(
        "workflows/Document",
        props! {
            document => document(user.id, artifact).await?,
            max_comment => MAX_COMMENT_CHARS,
        },
    ))
}
