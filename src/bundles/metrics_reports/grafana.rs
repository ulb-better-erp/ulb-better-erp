//! Availability and response time of every service from Grafana (#107,
//! KPI-03): the settings from the environment, the HTTP transport and the
//! hourly read (`ulb_bundle_metrics_reports::grafana` decides).
//!
//! * `GRAFANA_URL`, `GRAFANA_TOKEN_FILE` (a service account token),
//!   `GRAFANA_DATASOURCE_UID` (the Prometheus data source), and one query
//!   per metric with `$service`: `GRAFANA_AVAILABILITY_QUERY`,
//!   `GRAFANA_RESPONSE_TIME_QUERY`. None set: no Grafana, the page shows
//!   DORA only.
//! * The connection `grafana` carries V2 data in; like every new kind it
//!   starts cleared for V1, so nothing is read until two holders of
//!   `data_access.connections.clear` clear it for V2 (DAC-01).

use laravel::config::Section;
use laravel::db;
use laravel::http::client::{self, reqwest};
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;
use serde::Serialize;
use serde_json::Value;
use ulb_bundle_metrics_reports::grafana::{self, Raw, Settings, Transport};
use ulb_core::InformationClass;

use super::{KEY, Service, services};
use crate::outbox::Connection;

/// Seconds one request to Grafana may take.
pub const TIMEOUT_SECONDS: i64 = 10;

/// Grafana, for the service metrics it holds (V2).
pub const GRAFANA: Connection = Connection::External {
    kind: "grafana",
    carries: InformationClass::V2,
};

/// The variables as read from the environment.
#[derive(Debug, Clone, Section)]
pub struct GrafanaEnv {
    #[env("GRAFANA_URL")]
    pub url: Option<String>,
    #[env("GRAFANA_TOKEN_FILE")]
    pub token_file: Option<String>,
    #[env("GRAFANA_DATASOURCE_UID")]
    pub datasource: Option<String>,
    #[env("GRAFANA_AVAILABILITY_QUERY")]
    pub availability: Option<String>,
    #[env("GRAFANA_RESPONSE_TIME_QUERY")]
    pub response_time: Option<String>,
}

/// Sends `GET` requests to one Grafana with one token.
#[derive(Clone)]
pub struct Http {
    base: String,
    token: String,
}

impl std::fmt::Debug for Http {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The token never reaches a log.
        f.debug_struct("Http").field("base", &self.base).finish_non_exhaustive()
    }
}

impl Transport for Http {
    fn get(&self, path: &str) -> impl Future<Output = Result<(u16, Value), String>> + Send {
        let url = format!("{}{path}", self.base);
        let token = self.token.clone();
        async move {
            let response = client::get(url)
                .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
                .header("authorization", format!("Bearer {token}"))
                .header("accept", "application/json")
                .timeout(TIMEOUT_SECONDS.seconds())
                .await
                .map_err(|error| error.to_string())?;
            let status = response.status().as_u16();
            if (300..400).contains(&status) {
                return Err(format!("redirect ({status}) not followed"));
            }
            Ok((status, response.json::<Value>().unwrap_or(Value::Null)))
        }
    }
}

/// The checked settings and a transport with the token read now; `None`
/// when Grafana is not configured.
///
/// # Errors
///
/// A setting or the token file is wrong.
pub fn connect() -> Result<Option<(Settings, Http)>, String> {
    let config = laravel::config();
    let env = config.section::<GrafanaEnv>();
    let raw = Raw {
        url: env.url.as_deref(),
        token_file: env.token_file.as_deref(),
        datasource: env.datasource.as_deref(),
        availability: env.availability.as_deref(),
        response_time: env.response_time.as_deref(),
    };
    let Some(settings) = grafana::check(raw, config.app.env.as_str() == "production")? else {
        return Ok(None);
    };
    let content = std::fs::read_to_string(&settings.token_file)
        .map_err(|error| format!("`GRAFANA_TOKEN_FILE` cannot be read: {}", error.kind()))?;
    let token = ulb_bundle_gitlab_sync::settings::parse_token(&content)?.to_owned();
    let http = Http {
        base: settings.url.clone(),
        token,
    };
    Ok(Some((settings, http)))
}

/// What one read did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Services asked for.
    pub services: usize,
    /// Services Grafana did not answer for, one sentence each.
    pub failed: Vec<String>,
    /// Services not asked for because their link to `grafana` is held
    /// (`connections::links::held_for`, #369).
    pub held: usize,
}

fn reference(service: &Service) -> String {
    format!("system:{}/{}", service.namespace, service.name)
}

/// Asks Grafana about every service and stores what it said; a failure
/// keeps the last values and stores why.
///
/// # Errors
///
/// A database error.
pub async fn read(transport: &impl Transport, settings: &Settings) -> laravel::Result<Report> {
    let mut report = Report::default();
    for service in services().await? {
        let entity_ref = reference(&service);
        // Per service (#369): not linked, or its data above the clearance
        // (V3 in zone N): no request, no new row. Values read before the
        // hold stay, but never as current: the hold is their problem.
        if let Some(reason) = crate::outbox::connections::links::held_for(GRAFANA, &entity_ref).await {
            tracing::debug!(service = %entity_ref, %reason, "grafana read held");
            report.held += 1;
            let now = laravel::now().timestamp();
            db::query!(
                "UPDATE metrics_service_health SET problem = {reason}, updated_at = {now}
                 WHERE entity_ref = {entity_ref} AND problem IS DISTINCT FROM {reason}"
            )
            .statement()
            .await?;
            continue;
        }
        report.services += 1;
        let now = laravel::now().timestamp();
        match grafana::health(transport, settings, &service.name).await {
            Ok(health) => {
                let availability = health.availability_permille.map(i64::from);
                let response = health.response_ms.map(i64::from);
                db::query!(
                    "INSERT INTO metrics_service_health (entity_ref, availability_permille, response_ms, read_at, problem,
                         created_at, updated_at)
                     VALUES ({entity_ref}, {availability}, {response}, {now}, NULL, {now}, {now})
                     ON CONFLICT (entity_ref) DO UPDATE SET availability_permille = EXCLUDED.availability_permille,
                         response_ms = EXCLUDED.response_ms, read_at = EXCLUDED.read_at, problem = NULL,
                         updated_at = EXCLUDED.updated_at"
                )
                .statement()
                .await?;
            }
            Err(problem) => {
                report.failed.push(format!("{}: {problem}", service.name));
                db::query!(
                    "INSERT INTO metrics_service_health (entity_ref, problem, created_at, updated_at)
                     VALUES ({entity_ref}, {problem}, {now}, {now})
                     ON CONFLICT (entity_ref) DO UPDATE SET problem = EXCLUDED.problem, updated_at = EXCLUDED.updated_at"
                )
                .statement()
                .await?;
            }
        }
    }
    Ok(report)
}

/// The hourly read.
#[derive(Debug, Queueable)]
pub struct ReadGrafana;

inventory::submit! {
    crate::outbox::connections::ScheduledFlow { job: "metrics_reports.grafana", connection: GRAFANA }
}

/// One hourly read: nothing while the connection is not cleared, the
/// bundle is off or Grafana is not configured; otherwise what [`read`] did.
/// A wrong setting is the report's only failure.
///
/// # Errors
///
/// A database error.
pub async fn run() -> laravel::Result<Option<Report>> {
    if !crate::outbox::connections::admit("metrics_reports.grafana").await {
        return Ok(None);
    }
    let switches = crate::registry::all_switches().await?;
    if !ulb_core::registry::is_on(KEY, None, &switches, &crate::registry::depends_on) {
        return Ok(None);
    }
    match connect() {
        Ok(Some((settings, http))) => read(&http, &settings).await.map(Some),
        Ok(None) => Ok(None),
        Err(problem) => Ok(Some(Report {
            services: 0,
            failed: vec![problem],
            held: 0,
        })),
    }
}

#[job(name = "metrics_reports.grafana", timeout = 10.minutes())]
impl ReadGrafana {
    async fn handle(self) -> laravel::Result<()> {
        match run().await {
            Ok(Some(report)) => {
                tracing::info!(
                    services = report.services,
                    failed = report.failed.len(),
                    held = report.held,
                    "grafana read"
                )
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "grafana read failed"),
        }
        Ok(())
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(ReadGrafana).hourly_at(37).without_overlapping();
}
