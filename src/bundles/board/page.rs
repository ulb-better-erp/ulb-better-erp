//! The board's page `/board/spaces/{space_id}`, the space's slot "Board".
//! It reads with the same function as the command `board.show`.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::KEY;
use crate::models::User;
use crate::registry::Views;
use crate::spaces::{SpaceSlot, require_visible};

inventory::submit! {
    SpaceSlot { slot: ulb_core::space::Slot::Board, bundle: KEY, path: "/board/spaces/{space_id}" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/board",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/spaces/{space_id}", show);
            });
        },
        params: &[],
    }
}

/// `GET /board/spaces/{space_id}`: the space's board; `404` for who does
/// not see the space.
async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let id = params.get("space_id").and_then(|raw| raw.parse().ok()).or_abort(404)?;
    let space = require_visible(user.id, id).await?;
    let board = super::view::view(&user, &space).await?;
    Ok(inertia::render("board/Show", props! { board => board }))
}
