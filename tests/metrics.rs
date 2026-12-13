//! Metrics for Prometheus (#269): off without a token, `404` for anyone
//! without it, and with it every registered outbox kind, every registered
//! bundle and every metric the shipped alert rules
//! (`deploy/prometheus/alerts.yml`) name. Rendering details are unit tests
//! in `src/http/metrics.rs`.

use app::outbox;
use app::registry;
use laravel::testing::prelude::*;
use serde_json::json;
use ulb_core::outbox::Status;

const TOKEN: &str = "metrics-test-token";

fn with_token() -> Application {
    app::testing::configure().with_env("METRICS_TOKEN", TOKEN).create()
}

async fn scrape(app: &Application, authorization: Option<&str>) -> laravel::testing::TestResponse {
    let request = app.get("/metrics");
    match authorization {
        Some(value) => request.header("authorization", value).await,
        None => request.await,
    }
}

#[laravel::test]
async fn without_a_token_the_endpoint_does_not_exist(app: Application) {
    scrape(&app, None).await.assert_not_found();
    scrape(&app, Some(&format!("Bearer {TOKEN}"))).await.assert_not_found();
    scrape(&app, Some("Bearer ")).await.assert_not_found();
}

#[laravel::test(app = with_token)]
async fn only_the_scraper_with_the_token_gets_metrics(app: Application) {
    scrape(&app, None).await.assert_not_found();
    scrape(&app, Some("Bearer wrong")).await.assert_not_found();
    scrape(&app, Some(TOKEN)).await.assert_not_found();
    let response = scrape(&app, Some(&format!("Bearer {TOKEN}"))).await;
    response.assert_ok();
    assert_eq!(response.header("content-type"), Some(app::http::metrics::CONTENT_TYPE));
}

#[laravel::test(app = with_token)]
async fn every_outbox_kind_and_bundle_is_reported(app: Application) {
    // A failed entry shows up under its kind.
    outbox::record("mail.send", "metrics-1", &json!({})).await.unwrap();
    let row = outbox::OutboxEntry::query()
        .filter(outbox::OutboxEntry::dedupe_key.eq("metrics-1"))
        .first()
        .await
        .unwrap()
        .expect("recorded");
    let mut row = row;
    laravel::model::update!(row {
        status: Status::Failed.as_str().to_owned()
    })
    .await
    .unwrap();

    let text = scrape(&app, Some(&format!("Bearer {TOKEN}"))).await.text();
    let kinds: Vec<&str> = inventory::iter::<outbox::OutboxHandler>
        .into_iter()
        .map(|handler| handler.kind)
        .collect();
    assert!(!kinds.is_empty());
    for kind in kinds {
        for status in Status::ALL {
            let prefix = format!("ulb_outbox_entries{{kind=\"{kind}\",status=\"{}\"}} ", status.as_str());
            assert!(
                text.lines().any(|line| line.starts_with(&prefix)),
                "missing {prefix}\n{text}"
            );
        }
    }
    assert!(
        text.contains("ulb_outbox_entries{kind=\"mail.send\",status=\"failed\"} 1"),
        "{text}"
    );
    // Each entry is counted once, under its own kind and status only.
    let counted: u64 = text
        .lines()
        .filter(|line| line.starts_with("ulb_outbox_entries{"))
        .map(|line| line.rsplit(' ').next().unwrap_or_default().parse::<u64>().unwrap())
        .sum();
    assert_eq!(counted, 1, "{text}");
    for bundle in registry::bundles() {
        assert!(
            text.contains(&format!("ulb_bundle_on{{bundle=\"{}\"}} 1", bundle.key)),
            "{}",
            bundle.key
        );
    }
    registry::set_switch("chat", 0, false).await.unwrap();
    let text = scrape(&app, Some(&format!("Bearer {TOKEN}"))).await.text();
    assert!(text.contains("ulb_bundle_on{bundle=\"chat\"} 0"), "{text}");
}

#[laravel::test(app = with_token)]
async fn every_metric_of_the_alert_rules_exists(app: Application) {
    app.get("/no-such-page").await.assert_not_found();
    let text = scrape(&app, Some(&format!("Bearer {TOKEN}"))).await.text();
    let rules = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/prometheus/alerts.yml")).unwrap();
    let mut named = 0;
    for part in rules.split("ulb_").skip(1) {
        let name: String = part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let metric = format!("ulb_{name}");
        if metric == "ulb_" || metric.starts_with("ulb_better") {
            continue;
        }
        named += 1;
        assert!(
            text.lines()
                .any(|line| line.starts_with(&format!("{metric}{{")) || line.starts_with(&format!("{metric} "))),
            "alerts.yml names {metric}, which /metrics does not report"
        );
    }
    assert!(named >= 6, "only {named} metrics named");
    // The 404 above was counted.
    assert!(!text.contains("ulb_http_requests_total{class=\"4xx\"} 0"), "{text}");
}

/// The value of the unlabelled metric `name`.
fn value(text: &str, name: &str) -> u64 {
    let prefix = format!("{name} ");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("no {name} in {text}"))
}

#[laravel::test(app = with_token)]
async fn the_oldest_due_entry_is_reported_with_its_age(app: Application) {
    app.freeze_second();
    let text = scrape(&app, Some(&format!("Bearer {TOKEN}"))).await.text();
    assert_eq!(value(&text, "ulb_outbox_oldest_due_seconds"), 0, "nothing due");

    outbox::record("mail.send", "metrics-age", &json!({})).await.unwrap();
    let hour_ago = laravel::now().timestamp() - 3600.seconds();
    laravel::db::query!("UPDATE outbox_entries SET available_at = {hour_ago} WHERE dedupe_key = 'metrics-age'")
        .update()
        .await
        .unwrap();
    let text = scrape(&app, Some(&format!("Bearer {TOKEN}"))).await.text();
    assert_eq!(value(&text, "ulb_outbox_oldest_due_seconds"), 3600, "{text}");
}
