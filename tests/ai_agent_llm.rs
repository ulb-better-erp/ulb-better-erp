//! The agent's real provider (#854, slice 4b): it asks the BI platform's
//! central OpenAI-compatible providers (no second client), pairs tool
//! outputs with their calls, and reads the tokens of the answer. Recorded
//! answers of the HTTP fake, no live model. The flow around it is tested in
//! `tests/ai_agent_answer.rs`.

mod doors;

use std::sync::atomic::{AtomicU64, Ordering};

use app::bundles::ai_agent::llm::{Llm, messages_of};
use app::bundles::ai_agent::provider::{Provider, Request, Role, Turn};
use app::bundles::ai_agent::tools::ToolSpec;
use app::bundles::bi_platform::llm::MANAGE_LLM;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::roles::{Role as OrgRole, RoleAssignment, RolePermission};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_bi_platform::llm::Role as ChatRole;
use ulb_core::agent::{Reply, ToolCall};

const KEY_TEXT: &str = "sk-agent-0123456789";

static FILES: AtomicU64 = AtomicU64::new(0);

fn key_file() -> String {
    let path = std::env::temp_dir().join(format!(
        "llm-agent-{}-{}",
        std::process::id(),
        FILES.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(&path, format!("{KEY_TEXT}\n")).unwrap();
    path.to_string_lossy().into_owned()
}

async fn admin() -> User {
    let kind = create!(OrgUnitKind {
        key: "ebene",
        label: "Ebene",
        isolated: false,
        owns_services: false
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: None,
        kind_id: kind.id,
        name: "Wurzel"
    })
    .await
    .unwrap();
    let role = create!(OrgRole {
        org_unit_id: root.id,
        name: "KI-Admin"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: MANAGE_LLM
    })
    .await
    .unwrap();
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: root.id,
        user_id: user.id
    })
    .await
    .unwrap();
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: root.id
    })
    .await
    .unwrap();
    user
}

async fn save(app: &Application, admin: &User, name: &str) {
    let input = json!({
        "name": name,
        "base_url": "https://llm-agent.example.org/v1",
        "models": ["klein"],
        "default_model": "klein",
        "key_file": key_file(),
        "daily_tokens_per_person": 100_000,
        "monthly_tokens": 1_000_000,
    });
    let command = app::registry::command("bi_platform.llm.providers.save").unwrap();
    let (status, body) = doors::rest(app, admin, command, &input).await;
    assert_eq!(status, 200, "{body}");
}

/// Clears provider `name` for V2, the class of everything the agent sends
/// in zone N (CLS-03.1); without it every call is refused.
async fn cleared_for_v2(name: &str) {
    let kind = format!("llm-{name}");
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ({kind}, 'V2', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    // The clearance holds for the provider's address and key file (#912).
    let target = app::outbox::connections::target(&kind).await.unwrap();
    laravel::db::query!("UPDATE data_connections SET target = {target} WHERE kind = {kind}")
        .statement()
        .await
        .unwrap();
}

fn spec() -> ToolSpec {
    ToolSpec {
        name: "demo.read",
        description: "Reads a demo",
        input_schema: json!({ "type": "object", "properties": { "id": { "type": "integer" } } }),
        writes: false,
    }
}

fn call(id: &str, name: &str) -> ToolCall {
    ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments: json!({ "id": 1 }),
    }
}

fn asking(turns: Vec<Turn>) -> Request {
    Request {
        model: "klein".to_owned(),
        instructions: "Sei hilfreich.".to_owned(),
        turns,
        tools: vec![spec()],
    }
}

#[test]
fn the_instructions_come_first_and_each_tool_output_answers_the_next_call_in_order() {
    let mut asked = Turn::new(Role::Assistant, String::new());
    asked.calls = vec![call("c1", "demo.read"), call("c2", "demo.gone")];
    let turns = vec![
        Turn::new(Role::User, "Frage".to_owned()),
        Turn::new(Role::Assistant, "Früher".to_owned()),
        asked,
        Turn::new(Role::ToolOutput, "erstes".to_owned()),
        Turn::new(Role::ToolOutput, "zweites".to_owned()),
    ];
    let messages = messages_of("Regeln", &turns);
    let shape: Vec<(ChatRole, Option<&str>, Option<&str>)> = messages
        .iter()
        .map(|m| (m.role, m.content.as_deref(), m.tool_call_id.as_deref()))
        .collect();
    assert_eq!(
        shape,
        [
            (ChatRole::System, Some("Regeln"), None),
            (ChatRole::User, Some("Frage"), None),
            (ChatRole::Assistant, Some("Früher"), None),
            (ChatRole::Assistant, None, None),
            (ChatRole::Tool, Some("erstes"), Some("c1")),
            (ChatRole::Tool, Some("zweites"), Some("c2")),
        ]
    );
    let sent: Vec<(&str, &str, &str)> = messages[3]
        .tool_calls
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str(), c.arguments.as_str()))
        .collect();
    assert_eq!(
        sent,
        [("c1", "demo.read", "{\"id\":1}"), ("c2", "demo.gone", "{\"id\":1}")]
    );
}

#[test]
fn a_later_round_pairs_its_outputs_with_its_own_calls() {
    let mut first = Turn::new(Role::Assistant, String::new());
    first.calls = vec![call("a1", "demo.read")];
    let mut second = Turn::new(Role::Assistant, String::new());
    second.calls = vec![call("b1", "demo.read")];
    let turns = vec![
        first,
        Turn::new(Role::ToolOutput, "eins".to_owned()),
        second,
        Turn::new(Role::ToolOutput, "zwei".to_owned()),
    ];
    let ids: Vec<Option<String>> = messages_of("", &turns)
        .into_iter()
        .filter(|m| m.role == ChatRole::Tool)
        .map(|m| m.tool_call_id)
        .collect();
    assert_eq!(ids, [Some("a1".to_owned()), Some("b1".to_owned())]);
}

#[laravel::test]
async fn a_text_answer_comes_back_with_the_tokens_the_provider_reports(app: Application) {
    let admin = admin().await;
    save(&app, &admin, "zentral").await;
    cleared_for_v2("zentral").await;
    let http = client::fake().with(
        "llm-agent.example.org/v1/*",
        json!({
            "choices": [{ "message": { "role": "assistant", "content": "Hallo" }, "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 12 }
        }),
    );
    let reply = Llm::new(admin.id, "zentral".to_owned())
        .complete(asking(vec![Turn::new(Role::User, "Hi".to_owned())]))
        .await
        .unwrap();
    let Reply::Text { text, usage } = reply else {
        panic!("not a text reply");
    };
    assert_eq!((text.as_str(), usage.input, usage.output), ("Hallo", 30, 12));
    http.assert_sent(|request| {
        request.has_header("authorization", &format!("Bearer {KEY_TEXT}"))
            && request.json::<Value>().is_ok_and(|body| {
                body["model"] == "klein"
                    && body["messages"][0]["role"] == "system"
                    && body["messages"][0]["content"] == "Sei hilfreich."
                    && body["tools"][0]["function"]["name"] == "demo.read"
            })
    });
    http.assert_sent_count(1);
}

#[laravel::test]
async fn tool_calls_come_back_parsed_for_the_shared_loop(app: Application) {
    let admin = admin().await;
    save(&app, &admin, "zentral").await;
    cleared_for_v2("zentral").await;
    let _http = client::fake().with(
        "llm-agent.example.org/v1/*",
        json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{ "id": "t9", "type": "function", "function": { "name": "demo.read", "arguments": "{\"id\": 7}" } }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": { "prompt_tokens": 5, "completion_tokens": 3 }
        }),
    );
    let reply = Llm::new(admin.id, "zentral".to_owned())
        .complete(asking(vec![Turn::new(Role::User, "Hi".to_owned())]))
        .await
        .unwrap();
    let Reply::Tools { calls, usage } = reply else {
        panic!("not a tool reply");
    };
    assert_eq!(usage.total(), 8);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].id.as_str(), calls[0].name.as_str(), calls[0].arguments.clone()),
        ("t9", "demo.read", json!({ "id": 7 }))
    );
}

#[laravel::test]
async fn a_provider_that_is_not_configured_is_an_error_and_sends_nothing(_app: Application) {
    let admin = admin().await;
    let http = client::fake().prevent_stray_requests();
    let outcome = Llm::new(admin.id, "gibtsnicht".to_owned())
        .complete(asking(vec![Turn::new(Role::User, "Hi".to_owned())]))
        .await;
    assert!(outcome.is_err());
    http.assert_sent_count(0);
}

#[laravel::test]
async fn a_failing_provider_is_an_error_whose_text_has_no_key(app: Application) {
    let admin = admin().await;
    save(&app, &admin, "zentral").await;
    cleared_for_v2("zentral").await;
    let _http = client::fake().with(
        "llm-agent.example.org/v1/*",
        client::response().status(500).body(format!("down {KEY_TEXT}")),
    );
    let outcome = Llm::new(admin.id, "zentral".to_owned())
        .complete(asking(vec![Turn::new(Role::User, "Hi".to_owned())]))
        .await;
    let Err(text) = outcome else {
        panic!("a 500 must be an error");
    };
    assert!(
        !text.contains("nicht freigegeben"),
        "the call reached the provider: {text}"
    );
    assert!(!text.contains(KEY_TEXT), "the error text must not hold the key");
}

#[laravel::test]
async fn the_agent_asks_a_provider_only_up_to_its_clearance(app: Application) {
    let admin = admin().await;
    save(&app, &admin, "zentral").await;
    let http = client::fake().with("llm-agent.example.org/v1/*", json!({}));
    let error = Llm::new(admin.id, "zentral".to_owned())
        .complete(asking(vec![Turn::new(Role::User, "Hi".to_owned())]))
        .await
        .unwrap_err();
    assert!(error.starts_with("nicht freigegeben für dieses Modell"), "{error}");
    http.assert_sent_count(0);
    let logged: Vec<(String, String, String, String)> =
        laravel::db::query!("SELECT door, kind, context_class, outcome FROM ai_calls ORDER BY id")
            .select_as()
            .await
            .unwrap();
    assert_eq!(
        logged,
        [(
            "agent".to_owned(),
            "llm-zentral".to_owned(),
            "V2".to_owned(),
            "refused".to_owned()
        )],
        "a V1 provider gets nothing from the agent, and the refusal is logged"
    );
}
