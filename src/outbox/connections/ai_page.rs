//! The page `/ai-clearance`, "Welche KI darf was" (CLS-03.14): the matrix
//! of every model and the MCP door against the classes, for every
//! signed-in account (configuration, no persons).

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use ulb_core::registry::CORE;

use super::ai_calls::matrix;
use crate::models::User;
use crate::registry::{NavEntry, Views};

inventory::submit! {
    NavEntry { bundle: CORE, path: "/ai-clearance", label: "KI-Freigaben", icon: "zone" }
}

inventory::submit! {
    Views {
        bundle: CORE,
        prefix: "/ai-clearance",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
            });
        },
        params: &[],
    }
}

/// `GET /ai-clearance`: the matrix.
async fn index(Authenticated(_user): Authenticated<User>) -> laravel::Result<Page> {
    let matrix = matrix().await?;
    Ok(inertia::render(
        "ai-clearance/Index",
        props! {
            classes => matrix.classes,
            rows => matrix.rows,
        },
    ))
}
