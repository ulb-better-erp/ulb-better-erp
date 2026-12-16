//! Service metrics from Grafana (KPI-03): availability and response time
//! of a service, asked through Grafana's API from the Prometheus data
//! source Grafana already reads (Prometheus, `check_mk` and Loki stay behind
//! Grafana).
//!
//! The operator sets one query per metric, with `$service` where the
//! service's name goes (`GRAFANA_AVAILABILITY_QUERY`,
//! `GRAFANA_RESPONSE_TIME_QUERY`). Teams write no query: a catalog file
//! cannot make the platform read another department's numbers, and a name
//! is put in only when it is a plain catalog name (lower-case letters,
//! digits, `-`), so it cannot break out of a label value.
//!
//! * Availability: the query returns a ratio from 0 to 1; shown in tenths
//!   of a percent.
//! * Response time: the query returns seconds; shown in milliseconds.

use std::future::Future;

use serde::Serialize;
use serde_json::Value;

/// Where the service's name goes in a query.
pub const PLACEHOLDER: &str = "$service";

/// The settings as read from the environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Raw<'a> {
    pub url: Option<&'a str>,
    pub token_file: Option<&'a str>,
    pub datasource: Option<&'a str>,
    pub availability: Option<&'a str>,
    pub response_time: Option<&'a str>,
}

/// Checked settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Base URL without a trailing `/`.
    pub url: String,
    /// File holding the service account token.
    pub token_file: String,
    /// The uid of the Prometheus data source in Grafana.
    pub datasource: String,
    /// Query for availability, if set.
    pub availability: Option<String>,
    /// Query for response time, if set.
    pub response_time: Option<String>,
}

fn given(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// Whether `uid` is a Grafana uid: letters, digits, `-` and `_`, at most 40.
#[must_use]
pub fn is_uid(uid: &str) -> bool {
    !uid.is_empty()
        && uid.len() <= 40
        && uid
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

/// Checks the settings: none of URL, token file and data source set means
/// Grafana is not configured; some of them is a mistake. A query must name
/// `$service` exactly once.
///
/// # Errors
///
/// The problem, as the operator reads it.
pub fn check(raw: Raw<'_>, production: bool) -> Result<Option<Settings>, String> {
    let (url, token_file, datasource) = (given(raw.url), given(raw.token_file), given(raw.datasource));
    let (Some(url), Some(token_file), Some(datasource)) = (url, token_file, datasource) else {
        if url.is_none() && token_file.is_none() && datasource.is_none() {
            return Ok(None);
        }
        return Err("Grafana needs GRAFANA_URL, GRAFANA_TOKEN_FILE and GRAFANA_DATASOURCE_UID together".to_owned());
    };
    let url = ulb_bundle_gitlab_sync::settings::check_url(url, production)
        .map_err(|problem| problem.replace("GITLAB_URL", "GRAFANA_URL"))?;
    if !is_uid(datasource) {
        return Err(format!("`GRAFANA_DATASOURCE_UID` is no Grafana uid: `{datasource}`"));
    }
    let query = |name: &str, value: Option<&str>| -> Result<Option<String>, String> {
        match given(value) {
            None => Ok(None),
            Some(query) if query.matches(PLACEHOLDER).count() == 1 => Ok(Some(query.to_owned())),
            Some(_) => Err(format!("`{name}` must contain `{PLACEHOLDER}` exactly once")),
        }
    };
    Ok(Some(Settings {
        url,
        token_file: token_file.to_owned(),
        datasource: datasource.to_owned(),
        availability: query("GRAFANA_AVAILABILITY_QUERY", raw.availability)?,
        response_time: query("GRAFANA_RESPONSE_TIME_QUERY", raw.response_time)?,
    }))
}

/// Whether `name` may go into a query: a catalog name in lower case
/// (letters, digits, `-`), at most 63 characters.
#[must_use]
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// `query` with the service's name put in; `None` for a name that is not
/// plain.
#[must_use]
pub fn fill(query: &str, name: &str) -> Option<String> {
    is_plain_name(name).then(|| query.replace(PLACEHOLDER, name))
}

/// The path and query of an instant query through Grafana's data source
/// proxy for Prometheus.
#[must_use]
pub fn instant_query(datasource: &str, query: &str) -> String {
    format!(
        "/api/datasources/proxy/uid/{datasource}/api/v1/query?query={}",
        ulb_bundle_gitlab_sync::api::encode_value(query)
    )
}

/// The first value of a Prometheus instant answer: a vector's first sample
/// or a scalar. `None` for no sample, an error answer or a value that is no
/// finite number.
#[must_use]
pub fn value_of(answer: &Value) -> Option<f64> {
    if answer["status"] != "success" {
        return None;
    }
    let data = &answer["data"];
    let pair = match data["resultType"].as_str()? {
        "vector" => &data["result"][0]["value"],
        "scalar" => &data["result"],
        _ => return None,
    };
    pair[1].as_str()?.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Sends a `GET` to Grafana: path and query below its base URL; the answer's
/// status and JSON body.
pub trait Transport: Sync {
    fn get(&self, path: &str) -> impl Future<Output = Result<(u16, Value), String>> + Send;
}

/// What Grafana says about one service.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Health {
    /// Availability in tenths of a percent (`996` is 99.6 %).
    pub availability_permille: Option<u32>,
    /// Response time in milliseconds.
    pub response_ms: Option<u32>,
}

async fn ask(transport: &impl Transport, settings: &Settings, query: &str, name: &str) -> Result<Option<f64>, String> {
    let Some(filled) = fill(query, name) else {
        return Ok(None);
    };
    let (status, body) = transport.get(&instant_query(&settings.datasource, &filled)).await?;
    match status {
        200 => Ok(value_of(&body)),
        401 | 403 => Err(format!("Grafana refused the token ({status})")),
        status => Err(format!("Grafana answered {status}")),
    }
}

fn rounded(value: f64, factor: f64, max: f64) -> Option<u32> {
    let scaled = (value * factor).round();
    // Checked to be in range, so the cast keeps the value.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = scaled as u32;
    (0.0..=max).contains(&scaled).then_some(whole)
}

/// Asks Grafana for the health of service `name`. A metric without query,
/// without sample or out of range is `None`.
///
/// # Errors
///
/// When Grafana cannot be asked or refuses.
pub async fn health(transport: &impl Transport, settings: &Settings, name: &str) -> Result<Health, String> {
    let mut health = Health::default();
    if let Some(query) = &settings.availability {
        health.availability_permille = ask(transport, settings, query, name)
            .await?
            .and_then(|ratio| rounded(ratio, 1000.0, 1000.0));
    }
    if let Some(query) = &settings.response_time {
        health.response_ms = ask(transport, settings, query, name)
            .await?
            .and_then(|seconds| rounded(seconds, 1000.0, f64::from(u32::MAX)));
    }
    Ok(health)
}

#[cfg(test)]
#[path = "grafana_tests.rs"]
mod tests;
