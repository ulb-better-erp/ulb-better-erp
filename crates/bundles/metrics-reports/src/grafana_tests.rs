use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::json;

use super::*;
use crate::recorded::block_on;

const AVAILABILITY: &str = "avg_over_time(probe_success{service=\"$service\"}[90d])";
const RESPONSE: &str =
    "histogram_quantile(0.95, sum by (le) (rate(http_duration_seconds_bucket{service=\"$service\"}[90d])))";

fn raw() -> Raw<'static> {
    Raw {
        url: Some("https://grafana.example.test/"),
        token_file: Some("/run/secrets/grafana"),
        datasource: Some("prom-1"),
        availability: Some(AVAILABILITY),
        response_time: Some(RESPONSE),
    }
}

fn settings() -> Settings {
    check(raw(), true).unwrap().unwrap()
}

struct Fake {
    answers: BTreeMap<String, (u16, Value)>,
    seen: Mutex<Vec<String>>,
}

impl Fake {
    fn new(answers: &[(&str, u16, Value)]) -> Self {
        Self {
            answers: answers
                .iter()
                .map(|(query, status, body)| (instant_query("prom-1", query), (*status, body.clone())))
                .collect(),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl Transport for Fake {
    fn get(&self, path: &str) -> impl Future<Output = Result<(u16, Value), String>> + Send {
        self.seen.lock().unwrap().push(path.to_owned());
        std::future::ready(
            self.answers
                .get(path)
                .cloned()
                .ok_or_else(|| "connection refused".to_owned()),
        )
    }
}

fn vector(value: &str) -> Value {
    json!({ "status": "success", "data": { "resultType": "vector", "result": [{ "metric": {}, "value": [1_800_000_000, value] }] } })
}

#[test]
fn settings_are_all_or_none_and_queries_name_the_service_once() {
    assert_eq!(check(Raw::default(), true), Ok(None));
    let partial = Raw {
        datasource: None,
        ..raw()
    };
    assert!(check(partial, true).unwrap_err().contains("together"));
    let checked = settings();
    assert_eq!(checked.url, "https://grafana.example.test");
    assert_eq!(checked.availability.as_deref(), Some(AVAILABILITY));
    let plain = Raw {
        url: Some("http://grafana.example.test"),
        ..raw()
    };
    assert!(check(plain, true).unwrap_err().contains("GRAFANA_URL"));
    assert!(check(plain, false).is_ok());
}

#[test]
fn a_query_must_name_the_service_once_and_the_source_be_a_uid() {
    let twice = Raw {
        availability: Some("up{a=\"$service\",b=\"$service\"}"),
        ..raw()
    };
    assert!(check(twice, true).unwrap_err().contains("GRAFANA_AVAILABILITY_QUERY"));
    let none = Raw {
        response_time: Some("up"),
        ..raw()
    };
    assert!(check(none, true).unwrap_err().contains("GRAFANA_RESPONSE_TIME_QUERY"));
    let without = Raw {
        availability: Some("  "),
        response_time: None,
        ..raw()
    };
    assert_eq!(
        check(without, true).unwrap().map(|s| (s.availability, s.response_time)),
        Some((None, None))
    );
    let uid = Raw {
        datasource: Some("a/b"),
        ..raw()
    };
    assert!(check(uid, true).unwrap_err().contains("GRAFANA_DATASOURCE_UID"));
}

// req: KPI-03.1
#[test]
fn only_a_plain_catalog_name_goes_into_a_query() {
    assert_eq!(
        fill("up{s=\"$service\"}", "katalog-suche2").as_deref(),
        Some("up{s=\"katalog-suche2\"}")
    );
    for name in ["", "Katalog", "a\"}or{x=\"", "a b", "a.b", &"x".repeat(64)] {
        assert_eq!(fill("up{s=\"$service\"}", name), None, "{name}");
    }
    assert!(is_uid("prom_1-A"));
    assert!(!is_uid(""));
    assert!(!is_uid(&"x".repeat(41)));
}

#[test]
fn a_prometheus_answer_gives_its_first_value() {
    assert_eq!(value_of(&vector("0.996")), Some(0.996));
    let scalar = json!({ "status": "success", "data": { "resultType": "scalar", "result": [1, "1.25"] } });
    assert_eq!(value_of(&scalar), Some(1.25));
    let empty = json!({ "status": "success", "data": { "resultType": "vector", "result": [] } });
    assert_eq!(value_of(&empty), None);
    assert_eq!(value_of(&vector("NaN")), None);
    assert_eq!(value_of(&vector("+Inf")), None);
    assert_eq!(value_of(&json!({ "status": "error" })), None);
    let matrix = json!({ "status": "success", "data": { "resultType": "matrix", "result": [] } });
    assert_eq!(value_of(&matrix), None);
}

// req: KPI-03.1
#[test]
fn health_asks_grafana_for_availability_and_response_time() {
    let fake = Fake::new(&[
        (&AVAILABILITY.replace("$service", "portal"), 200, vector("0.99612")),
        (&RESPONSE.replace("$service", "portal"), 200, vector("1.2004")),
    ]);
    let health = block_on(health(&fake, &settings(), "portal")).unwrap();
    assert_eq!(
        health,
        Health {
            availability_permille: Some(996),
            response_ms: Some(1200)
        }
    );
    assert!(
        fake.seen.lock().unwrap()[0].starts_with("/api/datasources/proxy/uid/prom-1/api/v1/query?query=avg_over_time")
    );
}

#[test]
fn out_of_range_or_missing_values_are_absent_and_refusals_fail() {
    let fake = Fake::new(&[
        (&AVAILABILITY.replace("$service", "portal"), 200, vector("1.5")),
        (&RESPONSE.replace("$service", "portal"), 200, vector("-1")),
    ]);
    assert_eq!(block_on(health(&fake, &settings(), "portal")), Ok(Health::default()));
    // A name that is not plain asks nothing.
    let silent = Fake::new(&[]);
    assert_eq!(block_on(health(&silent, &settings(), "Portal!")), Ok(Health::default()));
    assert!(silent.seen.lock().unwrap().is_empty());
    let refused = Fake::new(&[(&AVAILABILITY.replace("$service", "portal"), 403, json!({}))]);
    assert_eq!(
        block_on(health(&refused, &settings(), "portal")),
        Err("Grafana refused the token (403)".to_owned())
    );
    let broken = Fake::new(&[(&AVAILABILITY.replace("$service", "portal"), 500, json!({}))]);
    assert_eq!(
        block_on(health(&broken, &settings(), "portal")),
        Err("Grafana answered 500".to_owned())
    );
    assert_eq!(
        block_on(health(&Fake::new(&[]), &settings(), "portal")),
        Err("connection refused".to_owned())
    );
}
