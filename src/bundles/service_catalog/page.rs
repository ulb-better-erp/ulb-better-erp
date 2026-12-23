//! The pages of the bundle `service-catalog`: the register `/services` and
//! one service `/services/{service}`. They read with the same functions as
//! the commands.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::commands::no_space_of_service;
use super::{KEY, definition, detail, owner_choices, register};
use crate::models::User;
use crate::registry::{NavEntry, SpaceOf, ViewParam, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/services", label: "Servicekatalog", icon: "catalog" }
}

inventory::submit! {
    NavEntry { bundle: KEY, path: "/services/lifecycle", label: "Dienst-Lebenszyklus", icon: "catalog" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/services",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
                route.get("/lifecycle", lifecycle);
                route.get("/{service}", show);
            });
        },
        params: &[ViewParam { name: "service", space: SpaceOf::Object(no_space_of_service) }],
    }
}

/// `GET /services`: the register and the units the viewer may create drafts for.
async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "services/Index",
        props! {
            services => register(user.id).await?,
            owners => owner_choices(user.id).await?,
        },
    ))
}

/// `GET /services/lifecycle`: the lifecycle overview (SLC-01.4).
async fn lifecycle(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "services/Lifecycle",
        props! { services => super::lifecycle::overview(user.id).await? },
    ))
}

/// `GET /services/{service}`: one service; `404` alike for hidden and missing.
async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let service = params
        .get("service")
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| laravel::abort(404))?;
    Ok(inertia::render(
        "services/Show",
        props! {
            service => detail(user.id, service).await?,
            fields => definition()?,
        },
    ))
}
