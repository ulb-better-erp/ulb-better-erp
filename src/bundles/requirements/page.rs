//! The bundle's pages: the requirements of every space the viewer sees
//! `/requirements` (with a form for a new one where they may write) and one
//! requirement `/requirements/{requirement_id}` with its sections, versions
//! and the approvals beside it (ANF-08). They read with the same functions
//! as the commands.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_requirements::{
    MAX_HEADING_CHARS, MAX_IMAGES, MAX_INTAKE_NAME_CHARS, MAX_LABEL_CHARS, MAX_MARKERS, MAX_SECTIONS, MAX_TEXT_CHARS,
    MAX_TITLE_CHARS, SCALE,
};

use super::{KEY, index, intake_of, may_write, open_intakes, readable_space, show};
use crate::models::User;
use crate::registry::{Call, NavEntry, SpaceFuture, SpaceOf, ViewParam, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/requirements", label: "Anforderungen", icon: "news" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/requirements",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", list);
                route.get("/{requirement_id}", detail);
            });
        },
        params: &[ViewParam { name: "requirement_id", space: SpaceOf::Object(page_space) }],
    }
}

fn page_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(Some(readable_space(call.user.id, call.id("requirement_id")?).await?)) })
}

fn limits() -> Value {
    json!({
        "title": MAX_TITLE_CHARS, "sections": MAX_SECTIONS, "heading": MAX_HEADING_CHARS, "text": MAX_TEXT_CHARS,
        "images": MAX_IMAGES, "markers": MAX_MARKERS, "label": MAX_LABEL_CHARS, "scale": SCALE,
        "intake_name": MAX_INTAKE_NAME_CHARS,
    })
}

/// `GET /requirements`: the list, the spaces the viewer may write in, the
/// open intakes to submit to (#74) and the intakes of the spaces the
/// viewer manages.
async fn list(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let requirements = index(user.id, None).await?;
    let tree = crate::org::load_tree().await?;
    let actor = crate::roles::actor(user.id).await?;
    let switches = crate::registry::all_switches().await?;
    let mut writable = Vec::new();
    let mut managed = Vec::new();
    for space in crate::spaces::visible_spaces(user.id).await? {
        if !ulb_core::registry::is_on(KEY, Some(space.id), &switches, &crate::registry::depends_on) {
            continue;
        }
        if may_write(user.id, &space).await? {
            writable.push(json!({ "id": space.id, "name": space.name }));
        }
        if actor
            .require(&tree, crate::spaces::SPACES_MANAGE, space.team_id)
            .is_ok()
        {
            managed.push(json!({ "id": space.id, "name": space.name, "intake": intake_of(&space).await? }));
        }
    }
    Ok(inertia::render(
        "requirements/Index",
        props! {
            requirements => requirements, writableSpaces => writable, intakes => open_intakes().await?,
            managed => managed, limits => limits(),
        },
    ))
}

/// The version a page asks for.
#[laravel::query]
pub struct VersionQuery {
    pub version: Option<String>,
}

/// `GET /requirements/{requirement_id}?version=N`: one requirement.
async fn detail(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
    Query(query): Query<VersionQuery>,
) -> laravel::Result<Page> {
    let id = params
        .get("requirement_id")
        .and_then(|raw| raw.parse().ok())
        .or_abort(404)?;
    let version = match query.version.as_deref() {
        None => None,
        Some(raw) => Some(raw.parse::<i32>().ok().or_abort(404)?),
    };
    let requirement = show(user.id, id, version).await?;
    Ok(inertia::render(
        "requirements/Show",
        props! { requirement => requirement, limits => limits() },
    ))
}
