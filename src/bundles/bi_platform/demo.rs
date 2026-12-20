//! Demo set `bi-platform` (#370, #413): two datasets over services of the demo
//! catalog, registered through the same function as the command. The OPAC
//! holds V2 data and belongs to Team 1.1.1, so its dataset needs a V2
//! clearance there; the harvester has no extra information, so it counts
//! as V2 owned by the root. A dashboard over the OPAC model lies in the
//! space of Team 1.1.1, imported like a certified file. A local LLM
//! provider (#415) is configured with some usage of today and one audited
//! chat turn (#416).

use ulb_bundle_bi_platform::{self as rules, DatasetInput};

use super::{BiDataset, BiPipeline, KEY, register};
use crate::identity::demo::{ADMIN, account};

/// The second person who deploys the demo pipeline.
const DEPLOYER: &str = "anna.weber@example.org";
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Key, title, description and sources of the demo datasets.
const DATASETS: [(&str, &str, &str, &[&str]); 2] = [
    (
        "opac_tickets_per_day",
        "Tickets des OPAC je Tag",
        "Eingegangene und gelöste Tickets des OPAC je Tag (Demo).",
        &["component:default/opac"],
    ),
    (
        "harvested_records_per_month",
        "Geerntete Datensätze je Monat",
        "Vom Harvester übernommene Datensätze je Monat und Quelle (Demo).",
        &["component:default/harvester"],
    ),
];

/// The demo dashboard in the space of Team 1.1.1, over the OPAC model.
fn demo_spec() -> serde_json::Value {
    serde_json::json!({
        "spec": "ulb-dashboard/1",
        "title": "OPAC-Tickets (Demo)",
        "filters": [{ "dimension": "opac_tickets_per_day.channel", "default": null }],
        "tiles": [
            {
                "id": "summe", "title": "Tickets in 90 Tagen",
                "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "time": { "range": "last_90_days" } },
                "chart": { "kind": "kpi", "y": "tickets" }
            },
            {
                "id": "woche", "title": "Tickets je Woche und Kanal",
                "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"],
                           "time": { "grain": "week", "range": "last_90_days" } },
                "chart": { "kind": "line", "x": "time", "y": "tickets", "color": "channel" }
            },
            {
                "id": "zustand", "title": "Tickets je Zustand",
                "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["state"] },
                "chart": { "kind": "bar", "x": "state", "y": "tickets" }
            }
        ]
    })
}

async fn seed_dashboard() -> laravel::Result<()> {
    {
        let space = crate::spaces::demo_space("Katalogdienste").await?;
        let spec = demo_spec();
        let title = spec["title"].as_str().unwrap_or_default().to_owned();
        if super::BiDashboard::first_where(super::BiDashboard::title.eq(title.as_str()))
            .await?
            .is_some()
        {
            return Ok(());
        }
        let admin = account(ADMIN).await?;
        super::dashboards::import(space.id, &spec, admin.id, "file").await?;
        Ok(())
    }
}

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org", "core-spaces", "software-catalog"],
        description: "Two BI datasets (OPAC tickets per day, V2 data of Team 1.1.1; harvested records per month) the demo pipeline opac_tickets in two versions, version 2 deployed by a second person, a dashboard of OPAC tickets in the space of Team 1.1.1, and one import secret (PIPE-16)",
        seed: seed_datasets,
    }
}

fn seed_datasets(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let admin = account(ADMIN).await?;
        for (key, title, description, sources) in DATASETS {
            if BiDataset::first_where(BiDataset::key.eq(key)).await?.is_some() {
                continue;
            }
            let dataset = rules::check(&DatasetInput {
                key: key.to_owned(),
                title: title.to_owned(),
                description: description.to_owned(),
                sources: sources.iter().map(|source| (*source).to_owned()).collect(),
            })
            .map_err(|error| laravel::abort_with(500, format!("demo dataset {key}: {error}")))?;
            register(admin.id, &dataset).await?;
        }
        seed_dashboard().await?;
        seed_provider(admin.id).await?;
        seed_pipeline(admin.id).await?;
        seed_secret(admin.id).await
    })
}

/// One secret for imports, so the list is not empty; its value is no
/// secret (PIPE-16).
async fn seed_secret(admin: u64) -> laravel::Result<()> {
    let ciphertext = laravel::crypt::encrypt_string("demo-value-not-secret")?;
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO bi_pipeline_secrets (name, class, value, updated_by, created_at, updated_at)
         VALUES ('opac_demo_api', 'V1', {ciphertext}, {admin}, {now}, {now})
         ON CONFLICT (name) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}

/// The demo pipeline, as in the repository.
const PIPELINE: &str = include_str!("../../../bi/pipelines/opac_tickets.py");

async fn seed_pipeline(admin: u64) -> laravel::Result<()> {
    use ulb_bundle_bi_platform::{pipeline, pipeline_sources};
    if BiPipeline::first_where(BiPipeline::key.eq("opac_tickets"))
        .await?
        .is_some()
    {
        return Ok(());
    }
    let latest = pipeline::parse(PIPELINE)
        .map_err(|problems| laravel::abort_with(500, format!("demo pipeline: {problems:?}")))?;
    let mut first = latest.clone();
    first.schedule = None;
    for spec in [first, latest] {
        super::pipelines::save(admin, &spec, &pipeline_sources(&spec)).await?;
    }
    deploy_pipeline().await
}

/// Version 2 deployed by a second person (four eyes, #376).
async fn deploy_pipeline() -> laravel::Result<()> {
    let pipeline = BiPipeline::first_where(BiPipeline::key.eq("opac_tickets"))
        .await?
        .ok_or_else(|| laravel::abort_with(500, "demo pipeline missing"))?;
    let version = super::BiPipelineVersion::query()
        .filter(super::BiPipelineVersion::pipeline_id.eq(pipeline.id))
        .filter(super::BiPipelineVersion::number.eq(2))
        .first()
        .await?
        .ok_or_else(|| laravel::abort_with(500, "demo pipeline version 2 missing"))?;
    let deployer = account(DEPLOYER).await?;
    super::deploy::record(pipeline.id, &version, deployer.id).await?;
    Ok(())
}

/// A local OpenAI-compatible provider (such as Ollama on its default port)
/// and some tokens the admin used today; its key file does not exist in a
/// demo, so the admin page shows it unreadable.
async fn seed_provider(admin_id: u64) -> laravel::Result<()> {
    if super::BiLlmProvider::first_where(super::BiLlmProvider::name.eq("lokal"))
        .await?
        .is_some()
    {
        return Ok(());
    }
    let provider = ulb_bundle_bi_platform::llm::check(&ulb_bundle_bi_platform::llm::ProviderInput {
        name: "lokal".to_owned(),
        base_url: "http://localhost:11434/v1".to_owned(),
        models: vec!["llama3.2".to_owned()],
        default_model: "llama3.2".to_owned(),
        key_file: "/run/secrets/llm-lokal".to_owned(),
        daily_tokens_per_person: 20_000,
        monthly_tokens: 1_000_000,
        is_default: true,
    })
    .map_err(|error| laravel::abort_with(500, format!("demo provider: {error}")))?;
    super::llm::store_provider(&provider).await?;
    super::llm::count("lokal", admin_id, 120).await?;
    seed_turn(admin_id).await
}

/// One audited chat turn of the admin (#416) that proposed the demo
/// dashboard, recorded like a real one.
async fn seed_turn(admin_id: u64) -> laravel::Result<()> {
    let tool = |tool: &str| super::chat::ToolRecord {
        tool: tool.to_owned(),
        status: 200,
    };
    let turn = super::chat::Turn {
        provider: "lokal".to_owned(),
        model: "llama3.2".to_owned(),
        answer: Some("Ich schlage drei Kacheln vor.".to_owned()),
        proposal: Some(demo_spec()),
        errors: Vec::new(),
        tool_calls: vec![tool("models"), tool("describe"), tool("query"), tool("propose")],
        steps: 4,
        tokens: 120,
        stopped: None,
    };
    super::chat_audit::record(admin_id, "Wie viele OPAC-Tickets kamen je Woche und Kanal?", &turn).await
}
