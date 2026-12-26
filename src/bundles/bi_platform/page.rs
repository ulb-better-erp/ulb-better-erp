//! The pages of bi-platform (#414, BI-07, BI-12): the dashboards a person
//! sees (`/bi`), one dashboard with its tiles drawn (`/bi/dashboards/{id}`)
//! and the manual builder (`/bi/builder`). They read with the same
//! functions as the commands; each tile runs through the same query path as
//! `bi_platform.query`, so a page shows nothing a command would refuse.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{KEY, dashboards, query, semantic};
use crate::models::User;
use crate::registry::{NavEntry, SpaceOf, ViewParam, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/bi", label: "Auswertungen", icon: "chart" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/bi",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
                route.get("/builder", builder);
                route.get("/dashboards/{dashboard_id}", show);
                route.get("/new-pipeline", super::pipelines::page::create);
                route.get("/pipelines/{key}", super::pipelines::page::edit);
            });
        },
        params: &[
            ViewParam { name: "dashboard_id", space: SpaceOf::Object(super::commands::space_of_dashboard) },
            ViewParam { name: "key", space: SpaceOf::Object(super::pipelines::page::no_space) },
        ],
    }
}

/// A space the person may create dashboards in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceChoice {
    pub id: u64,
    pub name: String,
}

/// A tile's answer, or why it has none.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TileAnswer {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<query::Answer>,
    /// `404` hidden model, `422` broken query, `503`/`504` warehouse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

/// Whether the bundle is on in a space, read as the commands' switch check
/// reads it: a page offers nothing there that a command would refuse.
///
/// # Errors
///
/// A database error.
async fn switched_on() -> laravel::Result<impl Fn(u64) -> bool> {
    let switches = crate::registry::all_switches().await?;
    Ok(move |space_id| ulb_core::registry::is_on(KEY, Some(space_id), &switches, &crate::registry::depends_on))
}

/// The spaces `user_id` sees, may create dashboards in and where the
/// bundle is on.
///
/// # Errors
///
/// A database error.
pub async fn editable_spaces(user_id: u64) -> laravel::Result<Vec<SpaceChoice>> {
    let on = switched_on().await?;
    let mut choices = Vec::new();
    for space in crate::spaces::visible_spaces(user_id).await? {
        if on(space.id) && dashboards::may_edit(user_id, &space).await? {
            choices.push(SpaceChoice {
                id: space.id,
                name: space.name,
            });
        }
    }
    Ok(choices)
}

/// The query of `tile` with the chosen filter values of its model added
/// as `in` conditions; a filter names `model.dimension`.
#[must_use]
pub fn filtered(tile_query: &Value, chosen: &BTreeMap<String, String>) -> Map<String, Value> {
    let mut input = tile_query.as_object().cloned().unwrap_or_default();
    let model = input
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut conditions = input
        .get("where")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (filter, value) in chosen {
        if let Some((filter_model, dimension)) = filter.split_once('.')
            && filter_model == model
            && !value.is_empty()
        {
            conditions.push(json!({ "dimension": dimension, "op": "in", "values": [value] }));
        }
    }
    if !conditions.is_empty() {
        input.insert("where".to_owned(), Value::Array(conditions));
    }
    input
}

/// The answers of every tile of `spec` for `user_id`, each on its own: a
/// tile that fails shows its status, the others still draw.
///
/// # Errors
///
/// None of its own; each tile's error becomes its status.
pub async fn answers(user_id: u64, spec: &Value, chosen: &BTreeMap<String, String>) -> Vec<TileAnswer> {
    let mut shown = Vec::new();
    for tile in spec["tiles"].as_array().into_iter().flatten() {
        let id = tile["id"].as_str().unwrap_or_default().to_owned();
        match query::run(user_id, &filtered(&tile["query"], chosen)).await {
            Ok(answer) => shown.push(TileAnswer {
                id,
                answer: Some(answer),
                status: None,
            }),
            Err(error) => shown.push(TileAnswer {
                id,
                answer: None,
                status: Some(error.status().as_u16()),
            }),
        }
    }
    shown
}

/// Longest filter value a page takes from its address, in characters.
pub const MAX_FILTER_VALUE: usize = 200;

/// The chosen values of the dashboard's filters: query parameters named
/// like a filter of the spec (at most [`MAX_FILTER_VALUE`] characters),
/// else the filter's default.
fn chosen(spec: &Value, params: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    spec["filters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|filter| {
            let dimension = filter["dimension"].as_str()?;
            let value = params
                .get(dimension)
                .filter(|value| value.chars().count() <= MAX_FILTER_VALUE)
                .cloned()
                .or_else(|| filter["default"].as_str().map(str::to_owned))?;
            Some((dimension.to_owned(), value))
        })
        .collect()
}

/// `GET /bi`: the dashboards the person sees, in spaces where the bundle
/// is on.
async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let on = switched_on().await?;
    let mut shown = dashboards::index(user.id, None).await?;
    shown.retain(|dashboard| on(dashboard.space_id));
    let (pipelines, author) = super::pipelines::page::overview(user.id).await?;
    Ok(inertia::render(
        "bi/Index",
        props! {
            dashboards => shown,
            editableSpaces => editable_spaces(user.id).await?,
            pipelines => pipelines,
            mayAuthorPipelines => author,
        },
    ))
}

/// `GET /bi/dashboards/{dashboard_id}?<model.dimension>=<value>`: one
/// dashboard, its tiles drawn with the chosen filter values.
async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
    request: Request,
) -> laravel::Result<Page> {
    let query: BTreeMap<String, String> = ulb_core::registry::parse_query(request.uri().query().unwrap_or_default())
        .into_iter()
        .collect();
    let id = params
        .get("dashboard_id")
        .and_then(|id| id.parse().ok())
        .or_abort(404)?;
    let dashboard = dashboards::show(user.id, id, None).await?;
    let chosen = chosen(&dashboard.spec, &query);
    let tiles = answers(user.id, &dashboard.spec, &chosen).await;
    Ok(inertia::render(
        "bi/Show",
        props! {
            dashboard => dashboard,
            tiles => tiles,
            chosen => chosen,
        },
    ))
}

#[laravel::query]
pub struct BuilderQuery {
    pub dashboard: Option<u64>,
    pub space: Option<u64>,
    /// A dashboard to start a new one from, such as a certified one (#417).
    pub copy: Option<u64>,
}

/// `GET /bi/builder?dashboard=<id>` edits the latest version,
/// `?space=<id>` starts a new dashboard there, `?copy=<id>` starts one
/// from the latest version of another (the way to edit a certified one).
/// Works without any LLM provider (BI-12).
async fn builder(Authenticated(user): Authenticated<User>, Query(query): Query<BuilderQuery>) -> laravel::Result<Page> {
    let dashboard = match query.dashboard {
        Some(id) => Some(dashboards::show(user.id, id, None).await?),
        None => None,
    };
    let copied = match query.copy {
        Some(id) => Some(dashboards::show(user.id, id, None).await?),
        None => None,
    };
    let on = switched_on().await?;
    if dashboard.iter().chain(&copied).any(|shown| !on(shown.space_id)) {
        return Err(crate::registry::switched_off_view(KEY));
    }
    if dashboard
        .as_ref()
        .is_some_and(|dashboard| !dashboard.may_edit || dashboard.certified)
    {
        return Err(laravel::abort(403));
    }
    let start = copied.map(|copied| copied.spec);
    let spaces = editable_spaces(user.id).await?;
    let space = query.space.filter(|id| spaces.iter().any(|choice| choice.id == *id));
    if dashboard.is_none() && spaces.is_empty() {
        return Err(laravel::abort(403));
    }
    Ok(inertia::render(
        "bi/Builder",
        props! {
            models => semantic::index(user.id).await?,
            dashboard => dashboard,
            editableSpaces => spaces,
            space => space,
            start => start,
            chat => super::llm::chat_offered().await?,
        },
    ))
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
