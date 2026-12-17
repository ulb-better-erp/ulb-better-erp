//! The page of the bundle `strategy-okr`: `/okr` shows the OKR of every
//! unit the viewer sees for one period (`?period=2027-H1`, else the current
//! year), with the forms of the units the viewer writes. It reads with the
//! same function as the command `strategy_okr.index`.

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::{KEY, overview, this_year};
use crate::models::User;
use crate::registry::{NavEntry, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/okr", label: "Strategie und OKR", icon: "target" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/okr",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
            });
        },
        params: &[],
    }
}

#[laravel::query]
pub struct OkrQuery {
    pub period: Option<String>,
}

/// `GET /okr`: the OKR of the period; a period that is none answers `422`,
/// as on the API.
async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<OkrQuery>) -> laravel::Result<Page> {
    let period = query.period.unwrap_or_else(this_year);
    Ok(inertia::render(
        "okr/Index",
        props! { overview => overview(user.id, &period).await? },
    ))
}
