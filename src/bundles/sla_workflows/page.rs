//! The page of the bundle `sla-workflows`: the central catalog
//! `/sla-categories`, read with the same functions as the commands.

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::{KEY, index, may_manage};
use crate::models::User;
use crate::registry::{NavEntry, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/sla-categories", label: "Kategorien und SLAs", icon: "flow" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/sla-categories",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", catalog);
            });
        },
        params: &[],
    }
}

/// The workflows a category may name, by name.
async fn workflows() -> laravel::Result<Vec<Value>> {
    let mut rows = crate::bundles::workflows::Workflow::query().get().await?;
    rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(rows
        .into_iter()
        .map(|row| json!({ "id": row.id, "name": row.name }))
        .collect())
}

/// `GET /sla-categories`: the catalog; managers also get the workflows to
/// choose from.
async fn catalog(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let manages = may_manage(user.id).await?;
    Ok(inertia::render(
        "sla/Index",
        props! {
            categories => index().await?,
            workflows => if manages { workflows().await? } else { Vec::new() },
            may_manage => manages,
        },
    ))
}
