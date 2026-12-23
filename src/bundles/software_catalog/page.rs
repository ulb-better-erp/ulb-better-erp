//! The pages of the bundle `software-catalog`: the catalog `/catalog` with
//! its filters, and one entity `/catalog/{kind}/{namespace}/{name}`. They
//! read with the same functions as the commands.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Map, Value};

use super::commands::{filter_of, no_space_of_entity, text_of};
use super::{KEY, change, detail, find, listing, meta};
use crate::models::User;
use crate::registry::{NavEntry, SpaceOf, ViewParam, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/catalog", label: "Software-Katalog", icon: "catalog" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/catalog",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
                route.get("/{kind}/{namespace}/{name}", show);
                route.get("/{kind}/{namespace}/{name}/docs", docs_page);
                route.get("/{kind}/{namespace}/{name}/docs-pictures", picture);
            });
        },
        params: &[
            ViewParam { name: "kind", space: SpaceOf::Object(no_space_of_entity) },
            ViewParam { name: "namespace", space: SpaceOf::Instance },
            ViewParam { name: "name", space: SpaceOf::Instance },
        ],
    }
}

#[laravel::query]
pub struct ListQuery {
    pub kind: Option<String>,
    pub owner: Option<String>,
    pub part_of: Option<String>,
    pub lifecycle: Option<String>,
    #[serde(rename = "type")]
    pub entity_type: Option<String>,
    pub q: Option<String>,
}

fn input_of(query: ListQuery) -> Map<String, Value> {
    [
        ("kind", query.kind),
        ("owner", query.owner),
        ("part_of", query.part_of),
        ("lifecycle", query.lifecycle),
        ("type", query.entity_type),
        ("q", query.q),
    ]
    .into_iter()
    .filter_map(|(key, value)| value.map(|value| (key.to_owned(), Value::String(value))))
    .collect()
}

/// `GET /catalog`: the filtered list.
async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<ListQuery>) -> laravel::Result<Page> {
    let input = input_of(query);
    let filter = filter_of(&input);
    Ok(inertia::render(
        "catalog/Index",
        props! {
            listing => listing(user.id, &filter).await?,
            filter => input,
        },
    ))
}

/// `GET /catalog/{kind}/{namespace}/{name}`: one entity.
async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let input: Map<String, Value> = params
        .into_iter()
        .map(|(key, value)| (key, Value::String(value)))
        .collect();
    let part = |name: &str| text_of(&input, name).or_abort(404);
    let (kind, namespace, name) = (part("kind")?, part("namespace")?, part("name")?);
    let entity = detail(user.id, &kind, &namespace, &name).await?;
    // The form's choices only for who may edit: units, and the persons the
    // editor sees (RCH-02).
    let choices = if entity.meta.may_edit {
        Some(meta::choices(user.id).await?)
    } else {
        None
    };
    // The change form (#339) only for who may ask for a change.
    let change_form = if entity.may_change {
        let (found, all) = find(&kind, &namespace, &name).await?;
        change::form(&found, &all)
    } else {
        None
    };
    Ok(inertia::render(
        "catalog/Show",
        props! {
            entity => entity,
            choices => choices,
            change_form => change_form,
        },
    ))
}

#[laravel::query]
pub struct DocsQuery {
    pub page: Option<String>,
    pub path: Option<String>,
}

fn entity_of(params: BTreeMap<String, String>) -> laravel::Result<(String, String, String)> {
    let input: Map<String, Value> = params
        .into_iter()
        .map(|(key, value)| (key, Value::String(value)))
        .collect();
    let part = |name: &str| text_of(&input, name).or_abort(404);
    Ok((part("kind")?, part("namespace")?, part("name")?))
}

/// `GET /catalog/{kind}/{namespace}/{name}/docs?page=...`: the entity's
/// TechDocs (#340), one page.
async fn docs_page(
    Authenticated(_user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
    Query(query): Query<DocsQuery>,
) -> laravel::Result<Page> {
    let (kind, namespace, name) = entity_of(params)?;
    let (entity, _) = find(&kind, &namespace, &name).await?;
    let view = super::docs::docs(&entity, query.page.as_deref()).await?;
    Ok(inertia::render(
        "catalog/Docs",
        props! {
            entity => ulb_bundle_software_catalog::view::summary(&entity),
            docs => view,
        },
    ))
}

/// `GET /catalog/{kind}/{namespace}/{name}/docs-pictures?path=...`: a
/// picture of the docs folder, never sniffed, never run (#340).
async fn picture(
    Authenticated(_user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
    Query(query): Query<DocsQuery>,
) -> laravel::Result<Response> {
    let (kind, namespace, name) = entity_of(params)?;
    let (entity, _) = find(&kind, &namespace, &name).await?;
    let path = query.path.or_abort(404)?;
    let (mime, bytes) = super::docs::picture(&entity, &path).await?;
    Ok(Download::new("bild", bytes).into_response().with_headers([
        ("content-type", mime.to_owned()),
        ("content-disposition", "inline".to_owned()),
        ("x-content-type-options", "nosniff".to_owned()),
        ("content-security-policy", "default-src 'none'; sandbox".to_owned()),
        ("cache-control", "private, max-age=300".to_owned()),
    ]))
}
