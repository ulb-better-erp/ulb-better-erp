//! LLM providers of the BI platform (#415, BI-11, BI-15): the admin
//! configures several OpenAI-compatible providers; each answers through
//! recorded answers of the HTTP fake (no live model); the key never leaves
//! its file except as the bearer of a call; budgets refuse before sending;
//! a provider's connection starts cleared for V1. The pure rules are
//! tested in `crates/bundles/bi-platform/src/llm_tests.rs`.

mod doors;

use std::sync::atomic::{AtomicU64, Ordering};

use app::bundles::bi_platform::llm::MANAGE_LLM;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

const KEY: &str = "sk-test-0123456789-SECRET";

static FILES: AtomicU64 = AtomicU64::new(0);

/// A key file of its own per call.
fn key_file() -> String {
    let path = std::env::temp_dir().join(format!(
        "llm-key-{}-{}",
        std::process::id(),
        FILES.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(&path, format!("{KEY}\n")).unwrap();
    path.to_string_lossy().into_owned()
}

/// An admin (both keys on the root) and a plain member.
async fn people() -> (User, User) {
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
    let role = create!(Role {
        org_unit_id: root.id,
        name: "KI-Admin"
    })
    .await
    .unwrap();
    for key in [MANAGE_LLM, CONNECTIONS_CLEAR] {
        create!(RolePermission {
            role_id: role.id,
            permission: key
        })
        .await
        .unwrap();
    }
    let admin = User::factory().create().await.unwrap();
    let member = User::factory().create().await.unwrap();
    for user in [&admin, &member] {
        create!(OrgUnitMember {
            org_unit_id: root.id,
            user_id: user.id
        })
        .await
        .unwrap();
    }
    create!(RoleAssignment {
        role_id: role.id,
        user_id: admin.id,
        org_unit_id: root.id
    })
    .await
    .unwrap();
    (admin, member)
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

fn provider(name: &str, base_url: &str, daily: u64) -> Value {
    json!({
        "name": name,
        "base_url": base_url,
        "models": ["klein", "gross"],
        "default_model": "klein",
        "key_file": key_file(),
        "daily_tokens_per_person": daily,
        "monthly_tokens": 100_000,
    })
}

fn answer(text: &str, tokens: u64) -> Value {
    json!({
        "choices": [{ "message": { "role": "assistant", "content": text }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": tokens / 2, "completion_tokens": tokens - tokens / 2 }
    })
}

/// Both doors; they must answer alike.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> Vec<(u16, Value)> {
    let rest = doors::rest(app, user, command(name), input).await;
    let tool = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, tool.0, "{name}: REST {} MCP {}", rest.1, tool.1);
    vec![rest, tool]
}

#[laravel::test]
async fn two_providers_each_answer_through_recorded_answers_req_bi_11_1_c03a(app: Application) {
    let (admin, _) = people().await;
    let http = client::fake()
        .with("llm-a.example.org/v1/*", answer("OK", 8))
        .with("10.0.0.5:8000/v1/*", answer("OK von intern", 6))
        .prevent_stray_requests();
    for input in [
        provider("extern", "https://llm-a.example.org/v1/", 100),
        provider("intern", "http://10.0.0.5:8000/v1", 100),
    ] {
        let (status, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &input).await;
        assert_eq!(status, 200, "{body}");
    }
    let (_, body) = doors::rest(
        &app,
        &admin,
        command("bi_platform.llm.providers.test"),
        &json!({ "name": "extern" }),
    )
    .await;
    assert_eq!(
        (body["reply"].clone(), body["tokens"].clone()),
        (json!("OK"), json!(8)),
        "{body}"
    );
    let (_, body) = doors::tool(
        &app,
        &admin,
        command("bi_platform.llm.providers.test"),
        &json!({ "name": "intern" }),
    )
    .await;
    assert_eq!(body["reply"], "OK von intern", "{body}");
    http.assert_sent(|request| {
        request.url() == "https://llm-a.example.org/v1/chat/completions"
            && request.has_header("authorization", &format!("Bearer {KEY}"))
            && request
                .json::<Value>()
                .is_ok_and(|body| body["model"] == "klein" && body["stream"] == false)
    });
    http.assert_sent(|request| request.url() == "http://10.0.0.5:8000/v1/chat/completions");
    http.assert_sent_count(2);
    let (_, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.index"), &json!({})).await;
    let names: Vec<&str> = body["providers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["extern", "intern"]);
    assert_eq!(body["providers"][0]["tokens_this_month"], 8);
    assert_eq!(body["providers"][0]["key_readable"], true);
}

/// The key reaches only the provider, as the bearer of a call: no answer
/// of any provider command shows it or its file, also when the provider
/// echoes it in a failure (B17).
#[laravel::test]
async fn the_api_key_never_appears_in_an_answer_req_bi_11_1_c03a(app: Application) {
    let (admin, _) = people().await;
    let input = provider("extern", "https://llm-a.example.org/v1", 100);
    let file = input["key_file"].as_str().unwrap().to_owned();
    let _http = client::fake().with(
        "llm-a.example.org/v1/*",
        client::sequence()
            .push(answer(&format!("Ihr Schlüssel ist {KEY}"), 4))
            .push(client::response().status(401).body(format!("invalid api key {KEY}"))),
    );
    let mut answers = both(&app, &admin, "bi_platform.llm.providers.save", &input).await;
    answers.extend(both(&app, &admin, "bi_platform.llm.providers.index", &json!({})).await);
    let test = json!({ "name": "extern" });
    answers.push(doors::rest(&app, &admin, command("bi_platform.llm.providers.test"), &test).await);
    assert_eq!(answers.last().unwrap().0, 200);
    assert!(
        answers.last().unwrap().1["reply"]
            .as_str()
            .unwrap()
            .contains("[redacted]"),
        "an echoed key is redacted"
    );
    answers.push(doors::rest(&app, &admin, command("bi_platform.llm.providers.test"), &test).await);
    assert_eq!(answers.last().unwrap().0, 502, "a failure names only the status");
    for (status, body) in &answers {
        let text = body.to_string();
        assert!(!text.contains(KEY) && !text.contains(&file), "{status}: {text}");
    }
}

/// A call over the person's daily budget is refused before it is sent
/// (B16).
#[laravel::test]
async fn a_call_over_budget_is_refused_before_it_is_sent_req_bi_15_1_8b98(app: Application) {
    let (admin, _) = people().await;
    let http = client::fake().with("llm-a.example.org/v1/*", answer("OK", 12));
    let input = provider("extern", "https://llm-a.example.org/v1", 10);
    doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &input).await;
    let test = json!({ "name": "extern" });
    assert_eq!(
        doors::rest(&app, &admin, command("bi_platform.llm.providers.test"), &test)
            .await
            .0,
        200
    );
    let (status, body) = doors::tool(&app, &admin, command("bi_platform.llm.providers.test"), &test).await;
    assert_eq!(status, 429, "{body}");
    assert!(body.to_string().contains("budget"), "{body}");
    http.assert_sent_count(1);
}

/// A new provider is a connection `llm-<name>` cleared for V1, listed and
/// raised like every other kind: two persons (#369).
#[laravel::test]
async fn a_new_provider_starts_cleared_for_open_data_only_req_bi_15_1_8b98(app: Application) {
    let (admin, member) = people().await;
    let input = provider("extern", "https://llm-a.example.org/v1", 100);
    let (_, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &input).await;
    assert_eq!(
        (body["connection"].clone(), body["cleared_up_to"].clone()),
        (json!("llm-extern"), json!("V1"))
    );
    let (_, body) = doors::rest(&app, &admin, command("data_access.connections.index"), &json!({})).await;
    let listed = body["connections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "llm-extern")
        .cloned();
    assert_eq!(listed.map(|c| c["cleared_up_to"].clone()), Some(json!("V1")), "{body}");
    let raise = json!({ "kind": "llm-extern", "class": "V2" });
    let (status, body) = doors::rest(&app, &admin, command("data_access.connections.clear"), &raise).await;
    assert_eq!(
        (status, body["status"].clone()),
        (200, json!("requested")),
        "one person only asks"
    );
    // Only the admin manages providers.
    for (name, input) in [
        ("bi_platform.llm.providers.index", json!({})),
        (
            "bi_platform.llm.providers.save",
            provider("zweiter", "https://llm-b.example.org/v1", 100),
        ),
        ("bi_platform.llm.providers.test", json!({ "name": "extern" })),
    ] {
        for (status, body) in both(&app, &member, name, &input).await {
            assert_eq!(status, 403, "{name}: {body}");
        }
    }
}

#[laravel::test]
async fn a_provider_the_rules_refuse_is_not_saved(app: Application) {
    let (admin, _) = people().await;
    let mut input = provider("extern", "http://llm.example.org/v1", 100);
    let (status, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &input).await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("base_url"), "{body}");
    input["base_url"] = json!("https://llm.example.org/v1");
    input["default_model"] = json!("riesig");
    assert_eq!(
        doors::tool(&app, &admin, command("bi_platform.llm.providers.save"), &input)
            .await
            .0,
        422
    );
    let (_, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.index"), &json!({})).await;
    assert_eq!(body["providers"], json!([]));
}

/// Only a file `llm-<name>` directly in the key directory is a key file:
/// no other file of the server can be named, and a link or an oversized
/// file is never read, so the admin cannot send a server secret to an
/// endpoint of their choice (B12).
#[laravel::test]
async fn only_a_key_file_of_the_key_directory_is_ever_sent(app: Application) {
    let (admin, _) = people().await;
    let http = client::fake().with("llm-a.example.org/v1/*", answer("OK", 4));
    let save = command("bi_platform.llm.providers.save");
    for path in ["/etc/passwd", "/proc/self/environ", "/run/secrets/db"] {
        let mut input = provider("extern", "https://llm-a.example.org/v1", 100);
        input["key_file"] = json!(path);
        assert_eq!(doors::rest(&app, &admin, save, &input).await.0, 422, "{path}");
    }
    let dir = std::env::temp_dir();
    let stem = format!("llm-guard-{}", std::process::id());
    let target = dir.join(format!("{stem}-target"));
    std::fs::write(&target, format!("{KEY}\n")).unwrap();
    let link = dir.join(format!("{stem}-link"));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let big = dir.join(format!("{stem}-big"));
    std::fs::write(
        &big,
        "k".repeat(usize::try_from(app::bundles::bi_platform::llm::MAX_KEY_BYTES).unwrap() + 1),
    )
    .unwrap();
    let edge = dir.join(format!("{stem}-edge"));
    std::fs::write(
        &edge,
        "k".repeat(usize::try_from(app::bundles::bi_platform::llm::MAX_KEY_BYTES).unwrap()),
    )
    .unwrap();
    for (file, readable) in [(&link, false), (&big, false), (&edge, true), (&target, true)] {
        let mut input = provider("extern", "https://llm-a.example.org/v1", 100);
        input["key_file"] = json!(file.to_string_lossy());
        let (status, body) = doors::rest(&app, &admin, save, &input).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["key_readable"], readable, "{}", file.display());
        let (status, _) = doors::rest(
            &app,
            &admin,
            command("bi_platform.llm.providers.test"),
            &json!({ "name": "extern" }),
        )
        .await;
        assert_eq!(status == 200, readable, "{}: {status}", file.display());
    }
    http.assert_sent_count(2);
    for file in [&link, &big, &edge, &target] {
        std::fs::remove_file(file).unwrap();
    }
}

/// Parallel calls reserve their tokens before sending, in one statement:
/// with 5 tokens a call, a budget of 10 admits two of three calls and a
/// budget of 11 all three; the person's daily budget and the provider's
/// monthly one alike (B16).
#[laravel::test]
async fn parallel_calls_never_pass_more_than_the_budget_admits(app: Application) {
    use app::bundles::bi_platform::llm::{provider as named, test, test_request};
    app.freeze_time();
    let (admin, _) = people().await;
    let http = client::fake().with("llm-a.example.org/v1/*", answer("OK", 5));
    let save = command("bi_platform.llm.providers.save");
    doors::rest(
        &app,
        &admin,
        save,
        &provider("probe", "https://llm-a.example.org/v1", 1),
    )
    .await;
    let held = ulb_bundle_bi_platform::llm::reservation(&test_request(&named(Some("probe")).await.unwrap()));
    assert!(held > 5, "the prompt is reserved too: {held}");
    let big = 1000 * held;
    for (n, (daily, monthly, passed)) in [
        (held, big, 1),
        (held + 1, big, 2),
        (big, held, 1),
        (big, held + 1, 2),
        (2 * held + 1, big, 3),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("p{n}");
        let mut input = provider(&name, "https://llm-a.example.org/v1", daily);
        input["monthly_tokens"] = json!(monthly);
        let (status, body) = doors::rest(&app, &admin, save, &input).await;
        assert_eq!(status, 200, "{body}");
        let results = app::testing::at_once((0..3).map(|_| test(admin.id, &name))).await;
        let ok = results.iter().filter(|result| result.is_ok()).count();
        assert_eq!(ok, passed, "daily {daily}, monthly {monthly}");
        for refused in results.iter().filter_map(|result| result.as_ref().err()) {
            assert_eq!(refused.status().as_u16(), 429, "{refused}");
        }
        let (_, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.index"), &json!({})).await;
        let listed = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name.as_str())
            .cloned()
            .unwrap();
        assert_eq!(listed["tokens_this_month"], 5 * passed, "settled to the tokens used");
    }
    http.assert_sent_count(9);
}

/// An answer that reports no usage costs its whole reservation.
#[laravel::test]
async fn an_answer_without_usage_keeps_its_reservation(app: Application) {
    use app::bundles::bi_platform::llm::{provider as named, test_request};
    app.freeze_time();
    let (admin, _) = people().await;
    let _http = client::fake().with(
        "llm-a.example.org/v1/*",
        json!({ "choices": [{ "message": { "role": "assistant", "content": "OK" }, "finish_reason": "stop" }] }),
    );
    let input = provider("stumm", "https://llm-a.example.org/v1", 100_000);
    doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &input).await;
    let (status, body) = doors::rest(
        &app,
        &admin,
        command("bi_platform.llm.providers.test"),
        &json!({ "name": "stumm" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let held = ulb_bundle_bi_platform::llm::reservation(&test_request(&named(Some("stumm")).await.unwrap()));
    let (_, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.index"), &json!({})).await;
    assert_eq!(body["providers"][0]["tokens_this_month"], held);
}

/// A call that gets no answer gives its reservation back.
#[laravel::test]
async fn a_failed_call_gives_its_reservation_back(app: Application) {
    app.freeze_time();
    let (admin, _) = people().await;
    let _http = client::fake().with("llm-a.example.org/v1/*", client::response().status(500));
    let input = provider("extern", "https://llm-a.example.org/v1", 100);
    doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &input).await;
    let test = json!({ "name": "extern" });
    let (status, _) = doors::rest(&app, &admin, command("bi_platform.llm.providers.test"), &test).await;
    assert_eq!(status, 502);
    let (_, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.index"), &json!({})).await;
    assert_eq!(body["providers"][0]["tokens_this_month"], 0);
}
