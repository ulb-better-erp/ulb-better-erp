//! The pages of the bundle `strategy-okr`: `/okr` shows the OKR of every
//! unit the viewer sees for one period (`?period=2027-H1`, else the current
//! year), with the forms of the units the viewer writes; `/okr/check-ins`
//! is the central check-in report (STR-08) and `/okr/roadmap` the measures
//! by quarter with their work items as numbers (STR-09, STR-10). All three
//! read with the same function as the command `strategy_okr.index`.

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
    NavEntry { bundle: KEY, path: "/okr/check-ins", label: "OKR-Check-in-Bericht", icon: "chart" }
}

inventory::submit! {
    NavEntry { bundle: KEY, path: "/okr/roadmap", label: "OKR-Roadmap", icon: "flow" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/okr",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
                route.get("/check-ins", check_ins);
                route.get("/roadmap", roadmap);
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
    render("okr/Index", user.id, query).await
}

/// `GET /okr/check-ins`: the central check-in report of the period (STR-08).
async fn check_ins(Authenticated(user): Authenticated<User>, Query(query): Query<OkrQuery>) -> laravel::Result<Page> {
    render("okr/CheckIns", user.id, query).await
}

/// `GET /okr/roadmap`: the measures of the period by quarter (STR-09, STR-10).
async fn roadmap(Authenticated(user): Authenticated<User>, Query(query): Query<OkrQuery>) -> laravel::Result<Page> {
    render("okr/Roadmap", user.id, query).await
}

async fn render(component: &str, user_id: u64, query: OkrQuery) -> laravel::Result<Page> {
    let period = query.period.unwrap_or_else(this_year);
    Ok(inertia::render(
        component,
        props! { overview => overview(user_id, &period).await? },
    ))
}
