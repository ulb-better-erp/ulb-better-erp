//! The BI chat (#416, BI-08, BI-15, BI-16): the LLM builds dashboards by
//! calling tools that are the person's own commands. Every provider answer
//! is recorded (HTTP fake); no test calls a live model.

mod bi_fixture;
mod doors;

use std::sync::atomic::{AtomicU64, Ordering};

use app::bundles::bi_platform::chat::{self, TOOLS};
use app::bundles::bi_platform::llm::MANAGE_LLM;
use app::models::User;
use bi_fixture::{command, dataset, gold_table, org, person, service};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::zone::data_access::READ_V2;

static FILES: AtomicU64 = AtomicU64::new(0);

/// A key file of its own per call, in the key directory of the tests.
fn key_file() -> String {
    let key = std::env::temp_dir().join(format!(
        "llm-chat-key-{}-{}",
        std::process::id(),
        FILES.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(&key, "sk-chat-test").unwrap();
    key.to_string_lossy().into_owned()
}

struct Chat {
    /// V2 clearance on team A, which owns the OPAC.
    reader: User,
    /// Member of team A without clearance.
    member: User,
    /// Configures providers; V1 only.
    admin: User,
    /// Team A.
    team: app::org::OrgUnit,
}

async fn setup(app: &Application) -> Chat {
    let org = org().await;
    let [a, _] = &org.teams;
    service("component:default/opac", "V2", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    gold_table().await;
    let chat = Chat {
        reader: person(a, &[READ_V2], a, &org.root).await,
        member: person(a, &[], a, &org.root).await,
        admin: person(&org.root, &[MANAGE_LLM], &org.root, &org.root).await,
        team: a.clone(),
    };
    let key = key_file();
    let provider = json!({
        "name": "intern", "base_url": "https://llm.example.org/v1", "models": ["klein"], "default_model": "klein",
        "key_file": key, "daily_tokens_per_person": 100_000, "monthly_tokens": 1_000_000, "is_default": true,
    });
    let (status, body) = doors::rest(app, &chat.admin, command("bi_platform.llm.providers.save"), &provider).await;
    assert_eq!(status, 200, "{body}");
    chat
}

fn calls(calls: &[(&str, &str, Value)]) -> Value {
    let tool_calls: Vec<Value> = calls
        .iter()
        .map(|(id, name, arguments)| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": arguments.to_string() } }))
        .collect();
    json!({
        "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": tool_calls }, "finish_reason": "tool_calls" }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
    })
}

fn text(content: &str) -> Value {
    json!({
        "choices": [{ "message": { "role": "assistant", "content": content }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
    })
}

fn weekly_spec() -> Value {
    json!({
        "spec": "ulb-dashboard/1",
        "title": "Tickets je Kanal, 90 Tage",
        "tiles": [{
            "id": "t1", "title": "Tickets je Woche",
            "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"],
                       "time": { "grain": "week", "range": "last_90_days" } },
            "chart": { "kind": "line", "x": "time", "y": "tickets", "color": "channel" }
        }]
    })
}

/// Inputs per tool: valid, refused and hidden ones. A new tool without an
/// entry here fails the test below.
fn inputs(tool: &str) -> Vec<Value> {
    let query = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"] });
    match tool {
        "models" => vec![json!({})],
        "describe" => vec![json!({ "name": "opac_tickets_per_day" }), json!({ "name": "missing" })],
        "query" => vec![
            query,
            json!({ "model": "opac_tickets_per_day", "measures": ["ticket_count"] }),
            json!({ "model": "missing", "measures": ["tickets"] }),
        ],
        "propose" => vec![
            json!({ "spec": weekly_spec() }),
            json!({ "spec": { "spec": "ulb-dashboard/1" } }),
        ],
        other => panic!("the chat tool `{other}` has no inputs in tests/bi_chat.rs: add them, so BI-16 covers it"),
    }
}

/// BI-16 (owner 2026-12-16 16:21 UTC): every tool the chat offers answers
/// as the same command on REST for the same person, refusals included, so
/// the LLM reaches nothing the person could not.
#[laravel::test]
async fn every_chat_tool_answers_as_the_persons_own_command_req_bi_16_1_414c(app: Application) {
    let chat = setup(&app).await;
    for (tool, name) in TOOLS {
        for input in inputs(tool) {
            for user in [&chat.reader, &chat.member, &chat.admin] {
                let arguments: Map<String, Value> = input.as_object().cloned().unwrap();
                let (status, body) = chat::tool(user, tool, arguments).await;
                let (rest_status, rest_body) = doors::rest(&app, user, command(name), &input).await;
                assert_eq!(
                    status, rest_status,
                    "{tool} {input} for user {}: {body} / {rest_body}",
                    user.id
                );
                if status == 200 {
                    assert_eq!(body, rest_body, "{tool} {input}");
                }
            }
        }
    }
    let (status, _) = chat::tool(&chat.reader, "bi_platform.dashboards.store", Map::new()).await;
    assert_eq!(status, 404, "only the four tools");
}

/// The chat module reads nothing but through the registry with the
/// requesting person: no table access, no account of its own.
#[test]
fn the_chat_reads_nothing_but_through_the_registry_req_bi_16_1_414c() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/bundles/bi_platform/chat.rs")).unwrap();
    for forbidden in [
        "laravel::db",
        "query!",
        "::find(",
        "first_where",
        "::query()",
        "(command.run)",
        "User::",
        "system_user",
        "service_account",
        "as_root",
    ] {
        assert!(!source.contains(forbidden), "chat.rs contains `{forbidden}`");
    }
    assert_eq!(
        source.matches("registry::execute(").count(),
        1,
        "one call through the registry"
    );
    assert!(
        source.contains("registry::execute(command, user.clone(), arguments)"),
        "with the requesting person"
    );
}

#[laravel::test]
async fn a_recorded_chat_proposes_a_valid_line_dashboard_req_bi_08_1_fc34(app: Application) {
    let chat = setup(&app).await;
    let http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence()
            .push(calls(&[("c1", "models", json!({}))]))
            .push(calls(&[("c2", "propose", json!({ "spec": weekly_spec() }))]))
            .push(text(
                "Hier ist Ihr Dashboard: Tickets je Kanal der letzten 90 Tage als Linie.",
            )),
    );
    let ask = json!({ "question": "Tickets pro Kanal der letzten 90 Tage als Linie" });
    let (status, body) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["proposal"], weekly_spec());
    assert_eq!(body["errors"], json!([]));
    assert_eq!(body["steps"], 2, "two tool calls");
    assert_eq!(body["stopped"], Value::Null);
    assert_eq!(
        body["tool_calls"],
        json!([{ "tool": "models", "status": 200 }, { "tool": "propose", "status": 200 }])
    );
    assert_eq!(body["tokens"], 45);
    let first: Value = serde_json::from_str(&sent_bodies(&http)[0]).unwrap();
    let offered: Vec<&Value> = first["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| &tool["function"]["name"])
        .collect();
    assert_eq!(offered, TOOLS.map(|(name, _)| json!(name)).iter().collect::<Vec<_>>());
    assert_eq!(first["messages"][0]["role"], "system");
    assert!(
        first["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Du schreibst nie SQL"),
        "{first}"
    );
    let (_, turns) = doors::rest(&app, &chat.reader, command("bi_platform.chat.turns"), &json!({})).await;
    assert_eq!(turns["turns"][0]["tools"], json!(["models", "propose"]));
    assert_eq!(turns["turns"][0]["proposed"], true);
    let (_, others) = doors::tool(&app, &chat.member, command("bi_platform.chat.turns"), &json!({})).await;
    assert_eq!(others["turns"], json!([]), "a turn belongs to its author");
}

fn sent_bodies(http: &client::HttpFake) -> Vec<String> {
    http.sent()
        .iter()
        .map(|request| request.json::<Value>().map(|body| body.to_string()).unwrap_or_default())
        .collect()
}

/// Rows of V1 data reach a new provider (cleared for V1); rows of V2 data
/// reach it never, until the connection is cleared for V2 (B8).
#[laravel::test]
async fn rows_go_to_a_provider_only_up_to_its_clearance_req_bi_15_2_600a(app: Application) {
    let chat = setup(&app).await;
    let query = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"] });
    let ask = json!({ "question": "Wie viele Tickets je Kanal?" });
    for (data, cleared, rows_sent) in [("V1", None, true), ("V2", None, false), ("V2", Some("V2"), true)] {
        service("component:default/opac", data, &chat.team).await;
        if let Some(class) = cleared {
            laravel::db::default_connection()
                .unwrap()
                .query(laravel::db::sqlx::AssertSqlSafe(format!(
                    "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('llm-intern', '{class}', now(), now())"
                )))
                .unprepared()
                .await
                .unwrap();
            // The clearance holds for the provider's address and key file (#912).
            let target = app::outbox::connections::target("llm-intern").await.unwrap();
            laravel::db::query!("UPDATE data_connections SET target = {target} WHERE kind = 'llm-intern'")
                .statement()
                .await
                .unwrap();
        }
        let http = client::fake().with(
            "llm.example.org/v1/*",
            client::sequence()
                .push(calls(&[("c1", "query", query.clone())]))
                .push(text("Mail und Portal.")),
        );
        let (status, body) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
        assert_eq!(status, 200, "{body}");
        let bodies = sent_bodies(&http);
        assert_eq!(bodies.len(), 2);
        assert_eq!(
            bodies[1].contains(r#"\"channel\":\"portal\""#),
            rows_sent,
            "data {data}, cleared {cleared:?}: {}",
            bodies[1]
        );
        assert_eq!(bodies[1].contains("rows_withheld"), !rows_sent);
        assert!(
            bodies[1].contains(r#"<tool-output name=\"query\">"#),
            "a tool answer reaches the model framed as data: {}",
            bodies[1]
        );
    }
}

/// A model that asks for anything outside the four tools, such as saving,
/// gets an unknown tool and changes nothing (B2, B14).
#[laravel::test]
async fn the_model_cannot_call_anything_outside_the_four_tools_req_bi_15_2_600a(app: Application) {
    let chat = setup(&app).await;
    let http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence()
            .push(calls(&[
                ("c1", "save", json!({ "spec": weekly_spec() })),
                (
                    "c2",
                    "bi_platform.dashboards.store",
                    json!({ "space_id": 1, "spec": weekly_spec(), "origin": "chat" }),
                ),
                ("c3", "query; DROP TABLE bi_dashboards", json!({})),
            ]))
            .push(text("Gespeichert.")),
    );
    let (status, body) = doors::rest(
        &app,
        &chat.reader,
        command("bi_platform.chat.ask"),
        &json!({ "question": "Speichere das" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let statuses: Vec<&Value> = body["tool_calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| &call["status"])
        .collect();
    assert_eq!(statuses, [&json!(404), &json!(404), &json!(404)]);
    let bodies = sent_bodies(&http);
    assert!(
        bodies[1].contains("unknown tool `save`; the tools are models, describe, query, propose"),
        "the model learns which tools there are: {}",
        bodies[1]
    );
    assert_eq!(body["proposal"], Value::Null);
    let (_, listed) = doors::rest(&app, &chat.reader, command("bi_platform.dashboards.index"), &json!({})).await;
    assert_eq!(listed["dashboards"], json!([]));
}

/// After five failed proposals the chat stops and shows the validator's
/// errors, so the builder can open on them.
#[laravel::test]
async fn the_repair_loop_stops_after_five_failed_proposals(app: Application) {
    let chat = setup(&app).await;
    let broken = json!({ "spec": { "spec": "ulb-dashboard/1", "title": "x", "tiles": [] } });
    let http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence().when_empty(calls(&[("c", "propose", broken)])),
    );
    let (status, body) = doors::rest(
        &app,
        &chat.reader,
        command("bi_platform.chat.ask"),
        &json!({ "question": "Mach was" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stopped"], "repairs");
    assert_eq!(body["steps"], 5);
    assert_eq!(body["errors"][0]["path"], "tiles", "{body}");
    http.assert_sent_count(5);
}

#[laravel::test]
async fn without_a_provider_the_chat_says_so(app: Application) {
    let chat = setup(&app).await;
    let ask = json!({ "question": "Hallo", "provider": "fehlt" });
    let (status, _) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 404);
}

/// The shared loop stops a chat that keeps calling tools after
/// MAX_TOOL_STEPS calls, and one that uses more tokens than the person
/// has left today (CHT-09).
#[laravel::test]
async fn the_chat_stops_at_the_step_limit_and_the_token_budget(app: Application) {
    app.freeze_time();
    let chat = setup(&app).await;
    let http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence().when_empty(calls(&[("c", "models", json!({}))])),
    );
    let ask = json!({ "question": "Immer weiter" });
    let (status, body) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stopped"], "steps", "{body}");
    assert_eq!(body["steps"], chat::MAX_TOOL_STEPS);
    http.assert_sent_count(chat::MAX_TOOL_STEPS + 1);
    let provider = json!({
        "name": "knapp", "base_url": "https://llm.example.org/v1", "models": ["klein"], "default_model": "klein",
        "key_file": key_file(), "daily_tokens_per_person": 20, "monthly_tokens": 1_000_000,
    });
    let (status, body) = doors::rest(&app, &chat.admin, command("bi_platform.llm.providers.save"), &provider).await;
    assert_eq!(status, 200, "{body}");
    let ask = json!({ "question": "Immer weiter", "provider": "knapp" });
    let (status, body) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (body["stopped"].clone(), body["tokens"].clone()),
        (json!("tokens"), json!(30)),
        "two answers of 15 tokens pass a budget of 20: {body}"
    );
}

/// B16: the request size bounds what a question can cost; the input
/// schema alone is not enforced, so the command checks it.
#[laravel::test]
async fn an_oversized_question_or_history_is_refused_before_any_call(app: Application) {
    let chat = setup(&app).await;
    let http = client::fake().with("llm.example.org/v1/*", text("nie"));
    let entry = |role: &str, length: usize| json!({ "role": role, "content": "x".repeat(length) });
    let refused = [
        json!({ "question": "" }),
        json!({ "question": "x".repeat(2001) }),
        json!({ "question": "x", "history": vec![entry("user", 1); 21] }),
        json!({ "question": "x", "history": [entry("system", 1)] }),
        json!({ "question": "x", "history": [entry("user", 20_001)] }),
        json!({ "question": "x", "history": [entry("user", 20_000), entry("assistant", 20_000), entry("user", 1)] }),
        json!({ "question": "x", "model": "y".repeat(100_000) }),
    ];
    for ask in refused {
        let (status, body) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
        assert_eq!(status, 422, "{body}");
    }
    http.assert_sent_count(0);
    let (_, turns) = doors::rest(&app, &chat.reader, command("bi_platform.chat.turns"), &json!({})).await;
    assert_eq!(turns["turns"], json!([]), "nothing reached a provider");
}

/// BI-15: a turn whose provider fails after a tool ran is audited too,
/// with the tools it called, before the error is answered.
#[laravel::test]
async fn a_failed_turn_is_audited_with_the_tools_it_ran(app: Application) {
    let chat = setup(&app).await;
    let query = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"] });
    let _http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence()
            .push(calls(&[("c1", "query", query)]))
            .when_empty(client::response().status(500)),
    );
    let ask = json!({ "question": "Tickets je Kanal" });
    let (status, body) = doors::rest(&app, &chat.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 502, "{body}");
    let (_, turns) = doors::rest(&app, &chat.reader, command("bi_platform.chat.turns"), &json!({})).await;
    assert_eq!(turns["turns"][0]["question"], "Tickets je Kanal", "{turns}");
    assert_eq!(turns["turns"][0]["tools"], json!(["query"]));
    assert_eq!(turns["turns"][0]["stopped"], "error");
    assert_eq!(turns["turns"][0]["tokens"], 15);
}
