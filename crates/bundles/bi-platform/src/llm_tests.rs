use serde_json::json;

use super::*;

fn input() -> ProviderInput {
    ProviderInput {
        name: "intern".to_owned(),
        base_url: "https://llm.example.org/v1/".to_owned(),
        models: vec!["small".to_owned(), "large".to_owned()],
        default_model: "small".to_owned(),
        key_file: "/run/secrets/llm-intern".to_owned(),
        daily_tokens_per_person: 1000,
        monthly_tokens: 100_000,
        is_default: true,
    }
}

fn refused(cases: Vec<(ProviderInput, ProviderError)>) {
    for (input, error) in cases {
        assert_eq!(check(&input), Err(error), "{input:?}");
    }
}

/// The valid input changed by `change`.
fn with(change: impl FnOnce(&mut ProviderInput)) -> ProviderInput {
    let mut changed = input();
    change(&mut changed);
    changed
}

#[test]
fn a_provider_is_an_internal_or_https_endpoint_with_a_key_file() {
    let provider = check(&input()).expect("valid");
    assert_eq!(provider.base_url, "https://llm.example.org/v1");
    assert_eq!(kind(&provider.name), "llm-intern");
    let local = with(|p| p.base_url = "http://10.0.0.5:8000/v1".to_owned());
    assert!(check(&local).is_ok(), "a model in the own network");
    assert!(kind_is_short(&kind(&"a".repeat(MAX_NAME))));
    refused(vec![
        (with(|p| p.name = "Intern".to_owned()), ProviderError::Name),
        (with(|p| p.name = "a".repeat(MAX_NAME + 1)), ProviderError::Name),
        (
            with(|p| p.base_url = "http://llm.example.org/v1".to_owned()),
            ProviderError::BaseUrl,
        ),
        (
            with(|p| p.base_url = "https://user:pw@llm.example.org".to_owned()),
            ProviderError::BaseUrl,
        ),
        (with(|p| p.key_file = "secrets/key".to_owned()), ProviderError::KeyFile),
        (
            with(|p| p.key_file = "/run/../etc/passwd".to_owned()),
            ProviderError::KeyFile,
        ),
    ]);
}

#[test]
fn models_and_budgets_are_checked() {
    refused(vec![
        (with(|p| p.models = vec![]), ProviderError::Models),
        (
            with(|p| p.models = vec!["small".to_owned(), "small".to_owned()]),
            ProviderError::Models,
        ),
        (
            with(|p| {
                p.models = vec!["two words".to_owned()];
                p.default_model = "two words".to_owned();
            }),
            ProviderError::Models,
        ),
        (
            with(|p| p.default_model = "huge".to_owned()),
            ProviderError::DefaultModel,
        ),
        (with(|p| p.monthly_tokens = 0), ProviderError::Budget),
    ]);
}

fn kind_is_short(kind: &str) -> bool {
    kind.len() <= 32
}

#[test]
fn a_call_over_either_budget_is_refused() {
    let provider = check(&input()).expect("valid");
    assert_eq!(allows(&provider, 999, 99_999), Ok(()));
    assert_eq!(
        allows(&provider, 1000, 0),
        Err(BudgetError::Person {
            used: 1000,
            limit: 1000
        })
    );
    assert_eq!(
        allows(&provider, 0, 100_000),
        Err(BudgetError::Provider {
            used: 100_000,
            limit: 100_000
        })
    );
}

#[test]
fn a_request_is_an_openai_chat_completion_with_tools() {
    let request = ChatRequest {
        model: "small".to_owned(),
        messages: vec![
            Message::text(Role::System, "Du baust Dashboards."),
            Message {
                role: Role::Assistant,
                content: None,
                tool_calls: vec![ToolCall {
                    id: "c1".to_owned(),
                    name: "models".to_owned(),
                    arguments: "{}".to_owned(),
                }],
                tool_call_id: None,
            },
            Message::tool("c1", "{\"models\":[]}"),
        ],
        tools: vec![Tool {
            name: "models".to_owned(),
            description: "Modelle".to_owned(),
            parameters: json!({ "type": "object" }),
        }],
        max_tokens: 500,
    };
    let body = request_body(&request);
    assert_eq!(body["model"], "small");
    assert_eq!(body["stream"], false);
    assert_eq!(
        body["messages"][0],
        json!({ "role": "system", "content": "Du baust Dashboards." })
    );
    assert_eq!(body["messages"][1]["tool_calls"][0]["function"]["name"], "models");
    assert_eq!(body["messages"][2]["tool_call_id"], "c1");
    assert_eq!(body["tools"][0]["type"], "function");
    assert!(
        request_body(&ChatRequest {
            tools: vec![],
            ..request
        })
        .get("tools")
        .is_none()
    );
}

#[test]
fn an_answer_with_text_or_tool_calls_is_read() {
    let answer = parse_answer(&json!({
        "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": [
            { "id": "c1", "type": "function", "function": { "name": "query", "arguments": "{\"model\":\"m\"}" } }
        ] }, "finish_reason": "tool_calls" }],
        "usage": { "prompt_tokens": 12, "completion_tokens": 5 }
    }))
    .expect("answer");
    assert_eq!(answer.message.tool_calls[0].name, "query");
    assert_eq!(answer.finish_reason, "tool_calls");
    assert_eq!(answer.usage.total(), 17);
    let text = parse_answer(&json!({ "choices": [{ "message": { "content": "OK" } }] })).expect("answer");
    assert_eq!(text.message.content.as_deref(), Some("OK"));
    assert_eq!((text.usage, text.finish_reason.as_str()), (Usage::default(), "stop"));
    for broken in [
        json!({}),
        json!({ "choices": [] }),
        json!({ "choices": [{}] }),
        json!({ "choices": [{ "message": { "tool_calls": [{ "function": { "name": "x" } }] } }] }),
    ] {
        assert!(parse_answer(&broken).is_err(), "{broken}");
    }
}

#[test]
fn a_secret_is_redacted_from_text_and_tool_calls() {
    let mut message = Message {
        role: Role::Assistant,
        content: Some("key sk-1 here".to_owned()),
        tool_calls: vec![ToolCall {
            id: "c".to_owned(),
            name: "q".to_owned(),
            arguments: "{\"k\":\"sk-1\"}".to_owned(),
        }],
        tool_call_id: None,
    };
    redact(&mut message, "");
    assert_eq!(message.content.as_deref(), Some("key sk-1 here"));
    redact(&mut message, "sk-1");
    assert_eq!(message.content.as_deref(), Some("key [redacted] here"));
    assert_eq!(message.tool_calls[0].arguments, "{\"k\":\"[redacted]\"}");
}

#[test]
fn a_name_takes_digits_and_dashes_and_the_model_list_its_limit() {
    for name in ["llm-2", "a1", "lokal-gpu-1"] {
        assert!(check(&with(|p| p.name = name.to_owned())).is_ok(), "{name}");
    }
    let models = |n: usize| (0..n).map(|i| format!("m{i}")).collect::<Vec<_>>();
    let full = with(|p| {
        p.models = models(MAX_MODELS);
        p.default_model = "m0".to_owned();
    });
    assert!(check(&full).is_ok(), "{MAX_MODELS} models");
    refused(vec![
        (with(|p| p.name = "llm_2".to_owned()), ProviderError::Name),
        (
            with(|p| {
                p.models = models(MAX_MODELS + 1);
                p.default_model = "m0".to_owned();
            }),
            ProviderError::Models,
        ),
    ]);
}

#[test]
fn a_key_file_is_an_llm_file_directly_in_the_key_directory() {
    let dir = "/run/secrets";
    for path in [
        "/run/secrets/llm-intern",
        "/run/secrets/llm-a",
        "/run/secrets/llm-gpu-2",
    ] {
        assert!(is_key_file_in(path, dir), "{path}");
        assert!(is_key_file_in(path, "/run/secrets/"), "{path} with a trailing slash");
    }
    let longest = format!("/run/secrets/llm-{}", "a".repeat(MAX_KEY_NAME - 4));
    assert!(is_key_file_in(&longest, dir), "a name of {MAX_KEY_NAME}");
    for path in [
        format!("{longest}a"),
        "/etc/passwd".to_owned(),
        "/proc/self/environ".to_owned(),
        "/run/secrets/db".to_owned(),
        "/run/secrets/llm-".to_owned(),
        "/run/secrets/llm-A".to_owned(),
        "/run/secrets/llm-a/b".to_owned(),
        "/run/secrets/llm-a.key".to_owned(),
        "/run/secretsx/llm-a".to_owned(),
        "/run/llm-a".to_owned(),
        "llm-a".to_owned(),
    ] {
        assert!(!is_key_file_in(&path, dir), "{path}");
    }
    assert!(!is_key_file_in("secrets/llm-a", "secrets"), "a relative directory");
}

fn history(entries: &[(&str, usize)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(role, length)| ((*role).to_owned(), "ä".repeat(*length)))
        .collect()
}

#[test]
fn a_chat_question_keeps_to_its_limits() {
    let fine = history(&[
        ("user", MAX_HISTORY_TEXT),
        ("assistant", MAX_HISTORY_TOTAL - MAX_HISTORY_TEXT),
    ]);
    let messages = check_question(&"ä".repeat(MAX_QUESTION), &fine).expect("at the limits");
    assert_eq!(
        messages.iter().map(|message| message.role).collect::<Vec<_>>(),
        [Role::User, Role::Assistant]
    );
    assert_eq!(messages[0].content.as_deref(), Some(fine[0].1.as_str()));
    assert_eq!(
        check_question("x", &history(&[("user", 0); MAX_HISTORY])).map(|m| m.len()),
        Ok(MAX_HISTORY)
    );
    let refused = [
        (String::new(), Vec::new(), "question: 1 to 2000 characters"),
        (
            "ä".repeat(MAX_QUESTION + 1),
            Vec::new(),
            "question: 1 to 2000 characters",
        ),
        (
            "x".to_owned(),
            history(&[("user", 0); MAX_HISTORY + 1]),
            "history: at most 20 entries",
        ),
        (
            "x".to_owned(),
            history(&[("user", 1), ("system", 1)]),
            "history.1.role: user or assistant",
        ),
        (
            "x".to_owned(),
            history(&[("tool", 1)]),
            "history.0.role: user or assistant",
        ),
        (
            "x".to_owned(),
            history(&[("user", MAX_HISTORY_TEXT + 1)]),
            "history.0.content: at most 20000 characters",
        ),
        (
            "x".to_owned(),
            history(&[("user", MAX_HISTORY_TEXT), ("user", MAX_HISTORY_TEXT), ("user", 1)]),
            "history: at most 40000 characters together",
        ),
    ];
    for (question, history, error) in refused {
        assert_eq!(check_question(&question, &history), Err(error.to_owned()), "{error}");
    }
}

#[test]
fn the_reservation_covers_the_prompt_and_the_answer() {
    let request = |text: &str| ChatRequest {
        model: "small".to_owned(),
        messages: vec![Message::text(Role::User, text)],
        tools: Vec::new(),
        max_tokens: 100,
    };
    let short = request("");
    let bytes = u64::try_from(request_body(&short).to_string().len()).expect("fits");
    assert_eq!(reservation(&short), bytes.div_ceil(3) + 100);
    assert_eq!(reservation(&request("abc")), (bytes + 3).div_ceil(3) + 100);
    assert_eq!(reservation(&request("abcd")), (bytes + 4).div_ceil(3) + 100);
    assert!(reservation(&request(&"x".repeat(30_000))) >= 10_100);
}

#[test]
fn an_answer_without_usage_costs_its_reservation() {
    let usage = |prompt_tokens, completion_tokens| Usage {
        prompt_tokens,
        completion_tokens,
    };
    assert_eq!(charge(usage(0, 0), 700), 700);
    assert_eq!(charge(usage(3, 4), 700), 7);
    assert_eq!(charge(usage(0, 1), 700), 1);
    assert_eq!(charge(usage(900, 0), 700), 900);
}

/// A connection kind names its provider, and only a provider's kind does
/// (#912).
#[test]
fn a_providers_kind_names_the_provider() {
    assert_eq!(kind("intern"), "llm-intern");
    assert_eq!(name_of(&kind("intern")), Some("intern"));
    assert_eq!(name_of("llm-"), Some(""));
    for other in ["gitlab", "bi-warehouse", "mcp-llm-x", "LLM-intern", ""] {
        assert_eq!(name_of(other), None, "{other}");
    }
}
