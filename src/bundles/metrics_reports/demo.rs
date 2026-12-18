//! Demo set `metrics-reports`: the two demo systems of the software catalog
//! become services (Katalogsuche owned by Team 1.1.1, the viewer by Team
//! 1.1.2), and their GitLab projects (those of the gitlab-sync demo set)
//! have deliveries as if read from GitLab: about two deployments a week to
//! the catalog, a few to the viewer, with merge requests and incidents.
//! Times count back from the seed, so the page always shows the last 90
//! days; ids are fixed, so a second run adds nothing. Grafana's values
//! for both are stored as if read; Abteilung 1.1 has released the report of
//! the second half of last year. Loaded only by `demo:seed`.

use serde_json::{Value, json};
use ulb_bundle_metrics_reports::DAY_MS;
use ulb_bundle_metrics_reports::dora::{Deployment, Incident};
use ulb_bundle_metrics_reports::gitlab::PRODUCTION;
use ulb_bundle_metrics_reports::gitlab::{ProjectRead, ReadDeployment, ReadIncident};

use super::sync::store_read;
use super::{DATA_CLASS_FIELD, KEY, now_ms};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Systems, their owning teams and projects (id, path).
const SERVICES: [(&str, &str, u64, &str); 2] = [
    (
        "system:default/katalogsuche",
        "Team 1.1.1",
        9101,
        "ulb-demo/katalogdienste/katalog",
    ),
    (
        "system:default/viewer",
        "Team 1.1.2",
        9102,
        "ulb-demo/digitale-sammlungen/viewer",
    ),
];

const HOUR: i64 = 3_600_000;

/// What Grafana says about the demo services: availability in tenths of a
/// percent, response time in milliseconds.
const HEALTH: [(&str, i64, i64); 2] = [
    ("system:default/katalogsuche", 996, 1200),
    ("system:default/viewer", 999, 350),
];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-org", "software-catalog", "gitlab-sync"],
        description: "Katalogsuche and the viewer as services with owning teams; 90 days of deployments, merge requests \
            and incidents of their GitLab projects; availability and response time as from Grafana",
        seed: seed_metrics,
    }
}

fn seed_metrics(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (reference, team, _, _) in SERVICES {
            own(reference, team).await?;
        }
        let now = now_ms();
        for (index, (_, _, project, path)) in SERVICES.into_iter().enumerate() {
            let read = deliveries(index, project, now);
            store_read(project, path, &read, now, now).await?;
        }
        // As if Grafana had answered (KPI-03).
        let seconds = laravel::now().timestamp();
        for (reference, availability, response) in HEALTH {
            laravel::db::query!(
                "INSERT INTO metrics_service_health (entity_ref, availability_permille, response_ms, read_at,
                     created_at, updated_at)
                 VALUES ({reference}, {availability}, {response}, {seconds}, {seconds}, {seconds})
                 ON CONFLICT (entity_ref) DO UPDATE SET availability_permille = EXCLUDED.availability_permille,
                     response_ms = EXCLUDED.response_ms, read_at = EXCLUDED.read_at"
            )
            .statement()
            .await?;
        }
        release_last_half_year().await
    })
}

/// The report of Abteilung 1.1 for the second half of last year, as if its
/// head had released it (#108): the division sees it, the directorate
/// does not (no yearly report yet). Kept if it is there.
async fn release_last_half_year() -> laravel::Result<()> {
    let unit = crate::org::unit_by_ref("Abteilung 1.1")
        .await?
        .map_err(|problem| laravel::abort_with(500, problem))?
        .id;
    let period = format!("{}-H2", laravel::now().year() - 1);
    let taken = super::MetricsReport::query()
        .filter(super::MetricsReport::org_unit_id.eq(unit))
        .filter(super::MetricsReport::period.eq(period.as_str()))
        .first()
        .await?;
    if taken.is_none() {
        let tree = crate::org::load_tree().await?;
        let services = super::reports::freeze(&tree, unit, |_| true).await?;
        super::reports::store(unit, &period, services, None).await?;
    }
    Ok(())
}

/// Gives the system `reference` its owning team and data class V2,
/// keeping its other values.
async fn own(reference: &str, team: &str) -> laravel::Result<()> {
    use crate::bundles::software_catalog::meta;
    let unit = crate::org::unit_by_ref(team)
        .await?
        .map_err(|problem| laravel::abort_with(500, problem))?;
    let mut values = meta::values_of(reference).await?;
    values.insert("owning_unit".to_owned(), json!(unit.id));
    values
        .entry(DATA_CLASS_FIELD.to_owned())
        .or_insert_with(|| Value::String("V2".to_owned()));
    meta::store(reference, &values).await
}

/// The deliveries of demo service `index`: the catalog deploys every
/// third or fourth day, the viewer every ten days; one in seven deployments
/// of the catalog is followed by an incident that is closed after a few
/// hours.
fn deliveries(index: usize, project: u64, now: i64) -> ProjectRead {
    let (every_days, count): (i64, u64) = if index == 0 { (3, 26) } else { (10, 9) };
    let base = project * 1000;
    let mut read = ProjectRead::default();
    for n in 0..count {
        let step = i64::try_from(n).unwrap_or_default();
        let finished_at = now - (step * every_days + step % 2) * DAY_MS - 2 * HOUR;
        let merged_at = (0..=step % 3)
            .map(|k| finished_at - (20 + 30 * k + step % 5 * 7) * HOUR)
            .collect();
        read.deployments.push(ReadDeployment {
            id: base + n,
            environment: PRODUCTION.to_owned(),
            deployment: Deployment { finished_at, merged_at },
        });
        if index == 0 && n % 7 == 3 {
            read.incidents.push(ReadIncident {
                id: base + 500 + n,
                incident: Incident {
                    opened_at: finished_at + HOUR,
                    closed_at: Some(finished_at + HOUR + (2 + step % 3) * HOUR),
                },
            });
        }
    }
    read
}

#[cfg(test)]
#[path = "demo_tests.rs"]
mod tests;
