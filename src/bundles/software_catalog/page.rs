//! The pages of the bundle `software-catalog`: the catalog `/catalog` with
//! its filters, and one entity `/catalog/{kind}/{namespace}/{name}`. They
//! read with the same functions as the commands.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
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
async fn index(Authenticated(_user): Authenticated<User>, Query(query): Query<ListQuery>) -> laravel::Result<Page> {
    let input = input_of(query);
    let filter = filter_of(&input);
    Ok(inertia::render(
        "catalog/Index",
        props! {
            listing => listing(&filter).await?,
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
