//! The page of the bundle `metrics-reports`: `/service-metrics` shows the services
//! the viewer may see as tabs and the metrics of one of them
//! (`?service=namespace/name`, else the first). It reads with the same
//! functions as the commands.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::{KEY, listing, metrics, now_ms, reports};
use crate::models::User;
use crate::registry::{NavEntry, SpaceOf, ViewParam, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/service-metrics", label: "Kennzahlen", icon: "chart" }
}

inventory::submit! {
    NavEntry { bundle: KEY, path: "/service-metrics/reports", label: "Kennzahlen-Berichte", icon: "chart" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/service-metrics",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
                route.get("/reports", reports_index);
                route.get("/reports/{report_id}", reports_show);
            });
        },
        params: &[ViewParam { name: "report_id", space: SpaceOf::Object(reports::report_space) }],
    }
}

#[laravel::query]
pub struct MetricsQuery {
    pub service: Option<String>,
}

/// `GET /metrics`: the services as tabs, the chosen one's metrics. A
/// service the viewer may not see answers `404`, as on the API.
async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<MetricsQuery>) -> laravel::Result<Page> {
    let services = listing(user.id).await?;
    let chosen = match query.service.as_deref() {
        Some(service) => {
            let (namespace, name) = service.split_once('/').or_abort(404)?;
            Some((namespace.to_owned(), name.to_owned()))
        }
        None => services
            .first()
            .map(|first| (first.namespace.clone(), first.name.clone())),
    };
    let shown = match chosen {
        Some((namespace, name)) => Some(metrics(user.id, &namespace, &name, now_ms()).await?),
        None => None,
    };
    Ok(inertia::render(
        "metrics/Index",
        props! {
            services => services,
            metrics => shown,
        },
    ))
}

/// `GET /service-metrics/reports`: the units whose reports the viewer reads,
/// with the periods released or pending (#108).
async fn reports_index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "metrics/Reports",
        props! { units => reports::index(user.id).await? },
    ))
}

/// `GET /service-metrics/reports/{report_id}`: one released report; `404`
/// as on the API for a level that does not see it.
async fn reports_show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let report_id: u64 = params.get("report_id").and_then(|raw| raw.parse().ok()).or_abort(404)?;
    Ok(inertia::render(
        "metrics/Report",
        props! { report => reports::show(user.id, report_id).await? },
    ))
}
