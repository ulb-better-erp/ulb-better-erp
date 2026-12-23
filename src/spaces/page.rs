//! The space page: name, class, sections and the visible slots.

use std::collections::BTreeMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::{detail, require_visible};
use crate::models::User;

/// `GET /spaces/{space_id}`; `404` for a space the user may not see.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let space_id = params.get("space_id").and_then(|raw| raw.parse().ok()).or_abort(404)?;
    let space = require_visible(user.id, space_id).await?;
    Ok(inertia::render(
        "spaces/Show",
        props! {
            space => detail(&space).await?,
            // What other bundles add for this viewer, such as the service
            // draft whose project the space is (SLC-09.6).
            notes => crate::registry::tallies::notes(user.id, space.id).await?,
        },
    ))
}
