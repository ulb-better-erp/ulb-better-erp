//! The gate and the log of AI calls (CLS-03, #708): a context goes to a
//! model only up to the clearance of the model's connection, and every
//! call, sent or refused, is logged with classes and model. Every provider
//! answer is recorded (HTTP fake); no test calls a live model.

mod bi_fixture;
mod doors;

use std::sync::atomic::{AtomicU64, Ordering};

use app::bundles::bi_platform::llm::{self, MANAGE_LLM};
use app::models::User;
use bi_fixture::{command, dataset, gold_table, org, person, service};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_bi_platform::llm::{ChatRequest, Message, Role};
use ulb_core::InformationClass;
use ulb_core::zone::data_access::{CONNECTIONS_CLEAR, READ_V2};

static FILES: AtomicU64 = AtomicU64::new(0);

/// A key file of its own per call, in the key directory of the tests.
fn key_file() -> String {
    let key = std::env::temp_dir().join(format!(
        "llm-ai-calls-key-{}-{}",
        std::process::id(),
        FILES.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(&key, "sk-ai-calls-test").unwrap();
    key.to_string_lossy().into_owned()
}

struct Setup {
    /// V2 clearance on team A, which owns the OPAC.
    reader: User,
    /// Member of team A without clearance.
    member: User,
    /// Two holders of the clearing key on the root.
    clearers: [User; 2],
}

/// The OPAC (`data` class) with its dataset, and the provider `intern`
/// with the models `klein` and `gross` and `daily` tokens per person.
async fn setup(app: &Application, data: &str, daily: u64) -> Setup {
    let org = org().await;
    let [a, _] = &org.teams;
    service("component:default/opac", data, a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    gold_table().await;
    let admin = person(&org.root, &[MANAGE_LLM], &org.root, &org.root).await;
    let provider = json!({
        "name": "intern", "base_url": "https://llm.example.org/v1", "models": ["klein", "gross"],
        "default_model": "klein", "key_file": key_file(), "daily_tokens_per_person": daily,
        "monthly_tokens": 1_000_000, "is_default": true,
    });
    let (status, body) = doors::rest(app, &admin, command("bi_platform.llm.providers.save"), &provider).await;
    assert_eq!(status, 200, "{body}");
    Setup {
        reader: person(a, &[READ_V2], a, &org.root).await,
        member: person(a, &[], a, &org.root).await,
        clearers: [
            person(&org.root, &[CONNECTIONS_CLEAR], &org.root, &org.root).await,
            person(&org.root, &[CONNECTIONS_CLEAR], &org.root, &org.root).await,
        ],
    }
}

/// Two holders of the key clear `llm-intern` for `class`.
async fn clear(app: &Application, setup: &Setup, class: &str) {
    let input = json!({ "kind": "llm-intern", "class": class });
    for clearer in &setup.clearers {
        let (status, body) = doors::rest(app, clearer, command("data_access.connections.clear"), &input).await;
        assert_eq!(status, 200, "{body}");
    }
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

fn query() -> Value {
    json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"] })
}

/// A recorded chat: the model queries the OPAC, then answers.
fn chat_answers() -> client::HttpFake {
    client::fake().with(
        "llm.example.org/v1/*",
        client::sequence()
            .push(calls(&[("c1", "query", query())]))
            .push(text("Mail und Portal.")),
    )
}

fn request(model: &str) -> ChatRequest {
    ChatRequest {
        model: model.to_owned(),
        messages: vec![Message::text(Role::User, "Fasse zusammen.")],
        tools: Vec::new(),
        max_tokens: 5,
    }
}

/// The logged calls `user` reads.
async fn logged(app: &Application, user: &User) -> Vec<Value> {
    let (status, body) = doors::rest(app, user, command("data_access.ai_calls.index"), &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["calls"].as_array().cloned().unwrap_or_default()
}

/// A new provider is cleared for open data only; one holder of the key
/// asks, a second one raises it, and then every model of the provider has
/// the new clearance.
#[laravel::test]
async fn a_provider_is_cleared_for_v1_until_two_raise_it_req_cls_03_1_8b17(app: Application) {
    let setup = setup(&app, "V1", 100_000).await;
    let provider = llm::provider(Some("intern")).await.unwrap();
    assert_eq!(llm::cleared(&provider).await.unwrap(), InformationClass::V1);
    let input = json!({ "kind": "llm-intern", "class": "V2" });
    let (status, body) = doors::rest(
        &app,
        &setup.clearers[0],
        command("data_access.connections.clear"),
        &input,
    )
    .await;
    assert_eq!((status, body["status"].as_str()), (200, Some("requested")), "{body}");
    assert_eq!(
        llm::cleared(&provider).await.unwrap(),
        InformationClass::V1,
        "one person is not enough"
    );
    let (status, body) = doors::rest(
        &app,
        &setup.clearers[1],
        command("data_access.connections.clear"),
        &input,
    )
    .await;
    assert_eq!((status, body["status"].as_str()), (200, Some("cleared")), "{body}");
    let http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence().push(text("OK")).push(text("OK")),
    );
    for model in ["klein", "gross"] {
        llm::complete(
            setup.reader.id,
            &provider,
            &request(model),
            "llm-test",
            InformationClass::V2,
        )
        .await
        .unwrap_or_else(|error| panic!("{model}: {error}"));
    }
    http.assert_sent_count(2);
    let calls = logged(&app, &setup.reader).await;
    let cleared: Vec<(&str, &str)> = calls
        .iter()
        .map(|call| (call["model"].as_str().unwrap(), call["cleared_up_to"].as_str().unwrap()))
        .collect();
    assert_eq!(cleared, [("gross", "V2"), ("klein", "V2")]);
}

/// A context above the model's clearance is refused before anything is
/// sent; at or below it, it goes.
#[laravel::test]
async fn a_context_goes_to_a_model_only_up_to_its_clearance_req_cls_03_2_48d1(app: Application) {
    let setup = setup(&app, "V1", 100_000).await;
    let provider = llm::provider(Some("intern")).await.unwrap();
    let http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence().push(text("OK")).push(text("OK")),
    );
    let refused = llm::complete(
        setup.reader.id,
        &provider,
        &request("klein"),
        "llm-test",
        InformationClass::V2,
    )
    .await
    .unwrap_err();
    assert_eq!(refused.status().as_u16(), 403);
    assert!(
        refused.to_string().contains("nicht freigegeben für dieses Modell"),
        "{refused}"
    );
    http.assert_sent_count(0);
    llm::complete(
        setup.reader.id,
        &provider,
        &request("klein"),
        "llm-test",
        InformationClass::V1,
    )
    .await
    .unwrap();
    http.assert_sent_count(1);
    clear(&app, &setup, "V2").await;
    llm::complete(
        setup.reader.id,
        &provider,
        &request("klein"),
        "llm-test",
        InformationClass::V2,
    )
    .await
    .unwrap();
    http.assert_sent_count(2);
}

/// In the chat nothing of data above the model's clearance is sent: V2
/// rows stay back from a model cleared for V1, which sees the columns
/// only, and reach it once it is cleared for V2.
#[laravel::test]
async fn nothing_above_the_clearance_reaches_the_model_in_the_chat_req_cls_03_2_48d1(app: Application) {
    let setup = setup(&app, "V2", 100_000).await;
    let ask = json!({ "question": "Wie viele Tickets je Kanal?" });
    for (cleared, rows_sent) in [(None, false), (Some("V2"), true)] {
        if let Some(class) = cleared {
            clear(&app, &setup, class).await;
        }
        let http = chat_answers();
        let (status, body) = doors::rest(&app, &setup.reader, command("bi_platform.chat.ask"), &ask).await;
        assert_eq!(status, 200, "{body}");
        let sent: Vec<String> = http
            .sent()
            .iter()
            .map(|request| request.json::<Value>().map(|body| body.to_string()).unwrap_or_default())
            .collect();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1].contains(r#"\"channel\":\"portal\""#), rows_sent, "{}", sent[1]);
    }
}

/// What the person may not read enters no context: the chat's query runs
/// as the person, so a member without clearance gets a refusal and the
/// model never sees a row, whatever the model is cleared for.
#[laravel::test]
async fn an_artefact_the_person_may_not_read_enters_no_ai_context_req_cls_03_3_4219(app: Application) {
    let setup = setup(&app, "V2", 100_000).await;
    clear(&app, &setup, "V2").await;
    let ask = json!({ "question": "Wie viele Tickets je Kanal?" });
    for (user, rows_sent) in [(&setup.member, false), (&setup.reader, true)] {
        let http = chat_answers();
        let (status, body) = doors::rest(&app, user, command("bi_platform.chat.ask"), &ask).await;
        assert_eq!(status, 200, "{body}");
        let sent: Vec<String> = http
            .sent()
            .iter()
            .map(|request| request.json::<Value>().map(|body| body.to_string()).unwrap_or_default())
            .collect();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1].contains(r#"\"channel\":\"portal\""#), rows_sent, "{}", sent[1]);
    }
}

/// The chat's answer carries the highest class the model was given: V1
/// without rows above it, V2 once V2 rows went to a model cleared for V2;
/// the audit keeps it.
#[laravel::test]
async fn an_ai_output_carries_the_highest_class_of_its_inputs_req_cls_03_11_6db1(app: Application) {
    let setup = setup(&app, "V2", 100_000).await;
    let ask = json!({ "question": "Wie viele Tickets je Kanal?" });
    let _http = chat_answers();
    let (status, body) = doors::rest(&app, &setup.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["class"], "V1", "rows withheld: the model saw no V2 data");
    clear(&app, &setup, "V2").await;
    let _http = chat_answers();
    let (status, body) = doors::rest(&app, &setup.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["class"], "V2", "{body}");
    let (_, turns) = doors::rest(&app, &setup.reader, command("bi_platform.chat.turns"), &json!({})).await;
    let classes: Vec<&str> = turns["turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|turn| turn["class"].as_str().unwrap())
        .collect();
    assert_eq!(classes, ["V2", "V1"]);
}

/// Every call that goes out is logged with the person's door, the model,
/// its clearance and the class of the context it carried.
#[laravel::test]
async fn every_allowed_ai_call_is_logged_with_classes_and_model_req_cls_03_16_be67(app: Application) {
    let setup = setup(&app, "V2", 100_000).await;
    clear(&app, &setup, "V2").await;
    let _http = chat_answers();
    let ask = json!({ "question": "Wie viele Tickets je Kanal?" });
    let (status, body) = doors::rest(&app, &setup.reader, command("bi_platform.chat.ask"), &ask).await;
    assert_eq!(status, 200, "{body}");
    let calls = logged(&app, &setup.reader).await;
    assert_eq!(calls.len(), 2, "one row per provider call: {calls:?}");
    for call in &calls {
        assert_eq!(call["door"], "bi-chat");
        assert_eq!(call["kind"], "llm-intern");
        assert_eq!(call["model"], "klein");
        assert_eq!(call["cleared_up_to"], "V2");
        assert_eq!(call["outcome"], "allowed");
        assert_eq!(call["reason"], "");
        assert_eq!(call["own"], true, "logged for the person who asked");
        assert!(!call.to_string().contains("portal"), "never content: {call}");
    }
    // Newest first: the second call carried the V2 rows of the query, the
    // first nothing but the question.
    let contexts: Vec<&str> = calls
        .iter()
        .map(|call| call["context_class"].as_str().unwrap())
        .collect();
    assert_eq!(contexts, ["V2", "V1"]);
}

/// Every refused call is logged the same way, with the reason: a context
/// above the clearance, a used-up budget, a model the provider lacks.
#[laravel::test]
async fn every_refused_ai_call_is_logged_with_classes_model_and_reason_req_cls_03_17_516b(app: Application) {
    let setup = setup(&app, "V1", 10).await;
    let provider = llm::provider(Some("intern")).await.unwrap();
    let http = client::fake().with("llm.example.org/v1/*", client::sequence().push(text("OK")));
    for (model, context, status) in [
        ("klein", InformationClass::V2, 403),
        ("riesig", InformationClass::V1, 422),
    ] {
        let refused = llm::complete(setup.reader.id, &provider, &request(model), "llm-test", context)
            .await
            .unwrap_err();
        assert_eq!(refused.status().as_u16(), status, "{refused}");
    }
    // One call uses up the budget of 10 tokens; the next is refused.
    llm::complete(
        setup.reader.id,
        &provider,
        &request("klein"),
        "llm-test",
        InformationClass::V1,
    )
    .await
    .unwrap();
    let refused = llm::complete(
        setup.reader.id,
        &provider,
        &request("klein"),
        "llm-test",
        InformationClass::V1,
    )
    .await
    .unwrap_err();
    assert_eq!(refused.status().as_u16(), 429, "{refused}");
    http.assert_sent_count(1);
    let calls = logged(&app, &setup.reader).await;
    let seen: Vec<(&str, &str, &str, &str)> = calls
        .iter()
        .map(|call| {
            (
                call["model"].as_str().unwrap(),
                call["context_class"].as_str().unwrap(),
                call["cleared_up_to"].as_str().unwrap(),
                call["outcome"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("klein", "V1", "V1", "refused"),
            ("klein", "V1", "V1", "allowed"),
            ("riesig", "V1", "V1", "refused"),
            ("klein", "V2", "V1", "refused"),
        ]
    );
    assert!(calls.iter().all(|call| call["door"] == "llm-test"), "{calls:?}");
    assert!(calls[0]["reason"].as_str().unwrap().contains("budget"), "{}", calls[0]);
    assert!(calls[2]["reason"].as_str().unwrap().contains("model"), "{}", calls[2]);
    assert!(
        calls[3]["reason"].as_str().unwrap().contains("nicht freigegeben"),
        "{}",
        calls[3]
    );
}

/// A holder of the clearing key on the root reads every call; anyone else
/// reads their own only.
#[laravel::test]
async fn the_key_holder_reads_every_ai_call_a_person_their_own_req_cls_03_18_3478(app: Application) {
    let setup = setup(&app, "V1", 100_000).await;
    let provider = llm::provider(Some("intern")).await.unwrap();
    let _http = client::fake().with(
        "llm.example.org/v1/*",
        client::sequence().push(text("OK")).push(text("OK")),
    );
    for user in [&setup.reader, &setup.member] {
        llm::complete(user.id, &provider, &request("klein"), "llm-test", InformationClass::V1)
            .await
            .unwrap();
    }
    for user in [&setup.reader, &setup.member] {
        let calls = logged(&app, user).await;
        assert_eq!(calls.len(), 1, "own only: {calls:?}");
        assert_eq!(calls[0]["own"], true);
    }
    let all = logged(&app, &setup.clearers[0]).await;
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|call| call["own"] == false));
    assert!(
        !all.iter().any(|call| call.to_string().contains("user")),
        "names nobody: {all:?}"
    );
}

/// The matrix behind the page "Welche KI darf was": every model of every
/// provider and the MCP door against the classes of the zone, for any
/// signed-in person, alike on REST and MCP; a model cleared for V1 may not
/// get V2 until it is cleared for it.
#[laravel::test]
async fn the_matrix_lists_every_model_and_the_mcp_door(app: Application) {
    let setup = setup(&app, "V1", 100_000).await;
    assert_eq!(
        matrix(&app, &setup.member).await,
        [
            (
                "llm-intern".to_owned(),
                "gross".to_owned(),
                "V1".to_owned(),
                json!([true, false])
            ),
            (
                "llm-intern".to_owned(),
                "klein".to_owned(),
                "V1".to_owned(),
                json!([true, false])
            ),
            (
                "mcp-client".to_owned(),
                String::new(),
                "V2".to_owned(),
                json!([true, true])
            ),
        ]
    );
    clear(&app, &setup, "V2").await;
    assert_eq!(
        matrix(&app, &setup.member).await,
        [
            (
                "llm-intern".to_owned(),
                "gross".to_owned(),
                "V2".to_owned(),
                json!([true, true])
            ),
            (
                "llm-intern".to_owned(),
                "klein".to_owned(),
                "V2".to_owned(),
                json!([true, true])
            ),
            (
                "mcp-client".to_owned(),
                String::new(),
                "V2".to_owned(),
                json!([true, true])
            ),
        ]
    );
}

/// The matrix's rows as (kind, model, clearance, allowed), after checking
/// that both doors answer alike and the zone admits V1 and V2 only.
async fn matrix(app: &Application, user: &User) -> Vec<(String, String, String, Value)> {
    let rest = doors::rest(app, user, command("data_access.ai_clearance.matrix"), &json!({})).await;
    let mcp = doors::tool(app, user, command("data_access.ai_clearance.matrix"), &json!({})).await;
    assert_eq!(rest, mcp);
    let (status, body) = rest;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["classes"], json!(["V1", "V2"]), "zone N admits no V3");
    body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let text = |key: &str| row[key].as_str().unwrap().to_owned();
            (
                text("kind"),
                text("model"),
                text("cleared_up_to"),
                row["allowed"].clone(),
            )
        })
        .collect()
}
