//! The web door of the bundle `wiki`: the wiki of a space with one page
//! open. Pages are written through the commands (`wiki.store`,
//! `wiki.update`) from the page, like every other web client.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use ulb_bundle_wiki::{MAX_CONTENT, MAX_TITLE};

use super::{KEY, page, wiki};
use crate::models::User;
use crate::registry::Views;
use crate::spaces::require_visible;

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/wiki",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/spaces/{space_id}", index);
            });
        },
        params: &[],
    }
}

#[laravel::query]
pub struct PageQuery {
    /// The open page; the first page by title when none is named.
    pub page: Option<u64>,
}

async fn index(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
    Query(query): Query<PageQuery>,
) -> laravel::Result<Page> {
    let space_id = params.get("space_id").and_then(|raw| raw.parse().ok()).or_abort(404)?;
    let space = require_visible(user.id, space_id).await?;
    let wiki = wiki(user.id, space.id).await?;
    let open = query.page.or_else(|| wiki.pages.first().map(|summary| summary.id));
    let current = match open {
        Some(page_id) => Some(page(user.id, space.id, page_id).await?),
        None => None,
    };
    Ok(inertia::render(
        "wiki/Index",
        props! {
            space => serde_json::json!({ "id": space.id, "name": space.name, "class": space.class }),
            wiki => wiki,
            current => current,
            limits => serde_json::json!({ "title": MAX_TITLE, "content": MAX_CONTENT }),
        },
    ))
}
