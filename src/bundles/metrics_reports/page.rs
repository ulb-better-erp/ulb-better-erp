//! The page of the bundle `metrics-reports`: `/service-metrics` shows the services
//! the viewer may see as tabs and the metrics of one of them
//! (`?service=namespace/name`, else the first). It reads with the same
//! functions as the commands.

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::{KEY, listing, metrics, now_ms};
use crate::models::User;
use crate::registry::{NavEntry, Views};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/service-metrics", label: "Kennzahlen", icon: "chart" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/service-metrics",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
            });
        },
        params: &[],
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
