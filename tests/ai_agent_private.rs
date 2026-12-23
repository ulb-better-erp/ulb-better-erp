//! The private conversation with the agent (#855, slice 4c, CHT-09.2,
//! `okf/architecture/ai-agent-answering.md` "Private conversation", abuse
//! A17 to A19): only the owner reads or writes it, the answer flow is that
//! of a mention with this conversation as the only context, one answer per
//! message, at most 200 messages a day. The flow itself is tested in
//! `tests/ai_agent_answer.rs`.

mod doors;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use app::bundles::ai_agent::answer::{BUDGET_USED_UP, FAILED, NOT_REACHABLE};
use app::bundles::ai_agent::provider::{self, Provider, Request};
use app::bundles::ai_agent::{private, settings, usage};
use app::models::User;
use app::registry::Command;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_ai_agent::settings::{DEFAULT_DAILY_TOKENS, Settings};
use ulb_core::agent::{Reply, Usage};

const CONNECTION: &str = "llm-openai";

static PROVIDER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn exclusive() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = PROVIDER.lock().await;
    provider::uninstall();
    guard
}

struct Fake {
    text: &'static str,
    requests: Mutex<Vec<Request>>,
}

impl Provider for Fake {
    fn complete<'a>(&'a self, request: Request) -> Pin<Box<dyn Future<Output = Result<Reply, String>> + Send + 'a>> {
        self.requests.lock().unwrap().push(request);
        let text = self.text.to_owned();
        Box::pin(async move {
            Ok(Reply::Text {
                text,
                usage: Usage { input: 10, output: 5 },
            })
        })
    }
}

fn answering(text: &'static str) -> Arc<Fake> {
    let fake = Arc::new(Fake {
        text,
        requests: Mutex::new(Vec::new()),
    });
    provider::install(fake.clone());
    fake
}

async fn configure(enabled: bool, cleared: &str) {
    let by = User::factory().create().await.unwrap();
    settings::persist(
        by.id,
        &Settings {
            name: "Robo".to_owned(),
            enabled,
            provider: "openai".to_owned(),
            model: "gpt-5".to_owned(),
            instructions: "Antworte knapp.".to_owned(),
            allow_list: Vec::new(),
            daily_tokens: DEFAULT_DAILY_TOKENS,
        },
    )
    .await
    .unwrap();
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ({CONNECTION}, {cleared}, {now}, {now})
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to"
    )
    .statement()
    .await
    .unwrap();
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

async fn send(app: &Application, user: &User, body: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("ai_agent.conversation.send"),
        &json!({ "body": body }),
    )
    .await
}

async fn shown(app: &Application, user: &User) -> Vec<(bool, String)> {
    let (status, body) = doors::rest(app, user, command("ai_agent.conversation.show"), &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["from_agent"].as_bool().unwrap(),
                m["body"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

async fn count(user: &User) -> i64 {
    let id = user.id;
    db::query!("SELECT count(*) FROM ai_agent_messages WHERE user_id = {id}")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap_or_default()
}

#[laravel::test]
async fn a_message_is_answered_in_the_same_conversation(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    let provider = answering("Hallo zurück.");
    let (status, body) = send(&app, &person, "  Hallo Robo  ").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        shown(&app, &person).await,
        [(false, "Hallo Robo".to_owned()), (true, "Hallo zurück.".to_owned())]
    );
    assert_eq!(provider.requests.lock().unwrap().len(), 1);
}

#[laravel::test]
async fn nobody_reads_writes_or_clears_the_conversation_of_another_a17(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let (first, second) = (
        User::factory().create().await.unwrap(),
        User::factory().create().await.unwrap(),
    );
    answering("Antwort.");
    send(&app, &first, "Geheim von der ersten Person").await;
    assert!(shown(&app, &second).await.is_empty());
    let (_, cleared) = doors::rest(&app, &second, command("ai_agent.conversation.clear"), &json!({})).await;
    assert_eq!(cleared["deleted"], 0);
    assert_eq!(count(&first).await, 2, "the other person's clear took nothing");
    // The person cannot name another conversation: the input has no user.
    let (status, _) = doors::rest(
        &app,
        &second,
        command("ai_agent.conversation.show"),
        &json!({ "user_id": first.id }),
    )
    .await;
    assert_eq!(status, 422);
    assert!(private::may_listen(&first, first.id));
    assert!(!private::may_listen(&second, first.id));
    assert_eq!(private::channel_of(first.id), format!("users.{}.agent", first.id));
}

#[laravel::test]
async fn the_context_holds_only_the_askers_own_conversation_a18(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let (first, second) = (
        User::factory().create().await.unwrap(),
        User::factory().create().await.unwrap(),
    );
    let provider = answering("Ok.");
    send(&app, &first, "Frage der ersten Person mit marker_eins").await;
    send(&app, &second, "Frage der zweiten Person").await;
    let requests = provider.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    let second_text: String = requests[1].turns.iter().map(|t| t.text.clone()).collect();
    assert!(second_text.contains("zweiten Person"), "{second_text}");
    assert!(!second_text.contains("marker_eins"), "{second_text}");
    assert!(
        requests[1]
            .turns
            .iter()
            .all(|t| t.text.starts_with("Ok.") || t.text.contains("zweiten")),
        "only this conversation: the person's text and the agent's own words"
    );
    let first_turns = requests[0].turns.len();
    assert_eq!(first_turns, 1, "the first request holds just the first message");
}

#[laravel::test]
async fn the_context_is_the_last_twenty_rows_up_to_the_message(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    let id = person.id;
    for number in 0..30 {
        let body = format!("alt {number}");
        db::query!(
            "INSERT INTO ai_agent_messages (user_id, from_agent, body, created_at, updated_at)
             VALUES ({id}, false, {body}, now(), now())"
        )
        .statement()
        .await
        .unwrap();
    }
    let provider = answering("Ok.");
    send(&app, &person, "jetzt").await;
    let turns = provider.requests.lock().unwrap()[0].turns.clone();
    assert_eq!(turns.len(), 20);
    assert!(turns.last().unwrap().text.contains("jetzt"));
    assert!(turns[0].text.contains("alt 11"), "{}", turns[0].text);
}

#[laravel::test]
async fn at_most_two_hundred_messages_a_day_and_the_agents_do_not_count_a19(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    let id = person.id;
    answering("Ok.");
    db::query!(
        "INSERT INTO ai_agent_messages (user_id, from_agent, body, created_at, updated_at)
         SELECT {id}, false, 'x', now(), now() FROM generate_series(1, 199)"
    )
    .statement()
    .await
    .unwrap();
    db::query!(
        "INSERT INTO ai_agent_messages (user_id, from_agent, body, created_at, updated_at)
         SELECT {id}, true, 'y', now(), now() FROM generate_series(1, 50)"
    )
    .statement()
    .await
    .unwrap();
    let (status, body) = send(&app, &person, "die zweihundertste").await;
    assert_eq!(status, 200, "{body}");
    let (status, _) = send(&app, &person, "die zweihunderteinte").await;
    assert_eq!(status, 429);
    db::query!("UPDATE ai_agent_messages SET created_at = now() - interval '2 days' WHERE user_id = {id}")
        .statement()
        .await
        .unwrap();
    let (status, _) = send(&app, &person, "ein neuer Tag").await;
    assert_eq!(status, 200, "old rows do not count");
}

#[laravel::test]
async fn an_empty_or_too_long_text_is_refused_and_stores_nothing_a19(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    assert_eq!(send(&app, &person, "   ").await.0, 422);
    assert_eq!(send(&app, &person, &"a".repeat(4001)).await.0, 422);
    assert_eq!(count(&person).await, 0);
}

#[laravel::test]
async fn one_answer_per_message_however_often_the_job_runs(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    let provider = answering("Einmal.");
    send(&app, &person, "Frage").await;
    let owner = person.id;
    let first = db::query!("SELECT id FROM ai_agent_messages WHERE user_id = {owner} AND from_agent = false")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap();
    let id = u64::try_from(first).unwrap();
    private::run(id).await.unwrap();
    let (a, b) = tokio::join!(private::run(id), private::run(id));
    a.unwrap();
    b.unwrap();
    assert_eq!(count(&person).await, 2);
    assert_eq!(provider.requests.lock().unwrap().len(), 1);
}

#[laravel::test]
async fn the_agents_own_message_is_never_answered(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    let provider = answering("Nie.");
    let id = person.id;
    let row = db::query!(
        "INSERT INTO ai_agent_messages (user_id, from_agent, body, created_at, updated_at)
         VALUES ({id}, true, 'Ich bin der Agent', now(), now()) RETURNING id"
    )
    .scalar::<i64>()
    .await
    .unwrap()
    .unwrap();
    private::run(u64::try_from(row).unwrap()).await.unwrap();
    assert_eq!(count(&person).await, 1);
    assert!(provider.requests.lock().unwrap().is_empty());
    let _ = app;
}

#[laravel::test]
async fn an_agent_that_is_off_stores_the_message_and_does_not_answer(app: Application) {
    let _provider = exclusive().await;
    configure(false, "V2").await;
    let person = User::factory().create().await.unwrap();
    let provider = answering("Nie.");
    assert_eq!(send(&app, &person, "Hallo?").await.0, 200);
    assert_eq!(shown(&app, &person).await, [(false, "Hallo?".to_owned())]);
    assert!(provider.requests.lock().unwrap().is_empty());
}

#[laravel::test]
async fn failures_are_one_plain_message_in_the_conversation(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    // No provider installed and none configured at the BI platform.
    send(&app, &person, "Eins").await;
    assert_eq!(shown(&app, &person).await.last().unwrap().1, NOT_REACHABLE);
    answering("Ok.");
    usage::record(person.id, DEFAULT_DAILY_TOKENS).await.unwrap();
    send(&app, &person, "Zwei").await;
    assert_eq!(shown(&app, &person).await.last().unwrap().1, BUDGET_USED_UP);
    let other = User::factory().create().await.unwrap();
    configure(true, "V1").await;
    send(&app, &other, "Drei").await;
    assert_eq!(
        shown(&app, &other).await.last().unwrap().1,
        FAILED,
        "not cleared for V2: nothing is sent"
    );
}

#[laravel::test]
async fn the_log_names_the_message_and_outcome_only(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    answering("Antwort mit marker_log.");
    send(&app, &person, "Frage mit marker_log").await;
    let owner = person.id;
    let log: Option<String> = db::query!(
        "SELECT string_agg(kind || ' ' || detail::text, E'\\n' ORDER BY id) FROM ai_agent_turns WHERE user_id = {owner}"
    )
    .scalar()
    .await
    .unwrap();
    let log = log.unwrap_or_default();
    assert!(
        log.contains("turn.claimed_private") && log.contains("turn.answered"),
        "{log}"
    );
    assert!(!log.contains("marker_log"), "no text in the log");
}

#[laravel::test]
async fn show_pages_back_and_clear_deletes_only_the_own_rows(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let (person, other) = (
        User::factory().create().await.unwrap(),
        User::factory().create().await.unwrap(),
    );
    answering("Ok.");
    for text in ["eins", "zwei", "drei"] {
        send(&app, &person, text).await;
    }
    send(&app, &other, "fremd").await;
    let (_, page) = doors::rest(
        &app,
        &person,
        command("ai_agent.conversation.show"),
        &json!({ "limit": 2 }),
    )
    .await;
    assert_eq!(page["messages"].as_array().unwrap().len(), 2);
    assert_eq!(page["more"], true);
    let before = page["messages"][0]["id"].as_u64().unwrap();
    let (_, older) = doors::rest(
        &app,
        &person,
        command("ai_agent.conversation.show"),
        &json!({ "limit": 2, "before": before }),
    )
    .await;
    let ids: Vec<u64> = older["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|id| *id < before));
    assert!(ids[0] < ids[1], "oldest first");
    let (_, cleared) = doors::rest(&app, &person, command("ai_agent.conversation.clear"), &json!({})).await;
    assert_eq!(cleared["deleted"], 6);
    assert_eq!(count(&person).await, 0);
    assert_eq!(count(&other).await, 2);
}

#[laravel::test]
async fn a_switched_off_bundle_never_answers_a_stored_message(_app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    let provider = answering("Nie.");
    let id = person.id;
    let row = db::query!(
        "INSERT INTO ai_agent_messages (user_id, from_agent, body, created_at, updated_at)
         VALUES ({id}, false, 'Hallo', now(), now()) RETURNING id"
    )
    .scalar::<i64>()
    .await
    .unwrap()
    .unwrap();
    app::registry::set_switch("ai-agent", 0, false).await.unwrap();
    private::run(u64::try_from(row).unwrap()).await.unwrap();
    assert!(provider.requests.lock().unwrap().is_empty(), "off for the instance");
    assert_eq!(count(&person).await, 1);
    app::registry::set_switch("ai-agent", 0, true).await.unwrap();
}

#[laravel::test]
async fn only_the_owner_passes_the_channel_check_a17(_app: Application) {
    let (owner, other) = (
        User::factory().create().await.unwrap(),
        User::factory().create().await.unwrap(),
    );
    let owner_id = owner.id;
    assert!(private::channel(Authenticated(owner), Params(owner_id)).await.unwrap());
    assert!(!private::channel(Authenticated(other), Params(owner_id)).await.unwrap());
}

#[laravel::test]
async fn both_messages_are_published_live_on_the_owners_private_channel(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    answering("Live beantwortet.");
    let broadcasts = laravel::broadcast::fake();
    send(&app, &person, "Live?").await;
    let records = broadcasts.broadcast_named("agent.message");
    assert_eq!(records.len(), 2, "the person's message and the answer");
    let channel = format!("private-{}", private::channel_of(person.id));
    assert!(records.iter().all(|record| record.channels == [channel.clone()]));
    let shown_now = shown(&app, &person).await;
    let published: Vec<(bool, String)> = records
        .iter()
        .map(|record| {
            (
                record.payload["from_agent"].as_bool().unwrap(),
                record.payload["body"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(published, shown_now, "as the show command lists them");
}

#[laravel::test]
async fn more_is_true_only_when_older_messages_exist(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let person = User::factory().create().await.unwrap();
    answering("Ok.");
    send(&app, &person, "eins").await;
    let page = |limit: u64| {
        let (app, person) = (&app, &person);
        async move {
            let (_, body) = doors::rest(
                app,
                person,
                command("ai_agent.conversation.show"),
                &json!({ "limit": limit }),
            )
            .await;
            (
                body["messages"].as_array().unwrap().len(),
                body["more"].as_bool().unwrap(),
            )
        }
    };
    assert_eq!(page(2).await, (2, false), "exactly one full page: nothing older");
    assert_eq!(page(1).await, (1, true));
    assert_eq!(page(3).await, (2, false));
}

/// The answer is read by the asker alone (#994): every tool of theirs is
/// offered, also a command of the instance, and their text is the question.
#[laravel::test]
async fn alone_with_the_agent_every_tool_is_offered_and_the_text_is_the_question(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let mut stored = settings::load().await.unwrap();
    stored.allow_list = vec!["ai_agent.status".to_owned()];
    let user = User::factory().create().await.unwrap();
    settings::persist(user.id, &stored).await.unwrap();
    let provider = answering("Ok.");
    send(&app, &user, "Wie ist dein Status?").await;
    let request = provider.requests.lock().unwrap().pop().expect("one request");
    let offered: Vec<&str> = request.tools.iter().map(|spec| spec.name).collect();
    assert_eq!(offered, ["ai_agent.status"]);
    assert_eq!(
        request.tools,
        app::bundles::ai_agent::tools::tools_for(&user).await.unwrap()
    );
    assert!(
        request.turns[0].text.starts_with("<tool-output name=\"asker\">"),
        "{}",
        request.turns[0].text
    );
    let rules = ulb_bundle_ai_agent::audience::FRAMES_NOTE;
    assert_eq!(request.instructions, format!("{rules}\n\nAntworte knapp."));
}

/// Alone with the asker a result takes no tool away (#994 limits a space
/// to one round): every step up to the limit runs.
#[laravel::test]
async fn alone_with_the_agent_every_round_of_tools_runs_up_to_the_step_limit(app: Application) {
    let _provider = exclusive().await;
    configure(true, "V2").await;
    let mut stored = settings::load().await.unwrap();
    stored.allow_list = vec!["ai_agent.status".to_owned()];
    let user = User::factory().create().await.unwrap();
    settings::persist(user.id, &stored).await.unwrap();
    struct Always(Mutex<usize>);
    impl Provider for Always {
        fn complete<'a>(
            &'a self,
            request: Request,
        ) -> Pin<Box<dyn Future<Output = Result<Reply, String>> + Send + 'a>> {
            *self.0.lock().unwrap() += 1;
            assert_eq!(request.tools.len(), 1, "the tool stays offered");
            Box::pin(async {
                Ok(Reply::Tools {
                    calls: vec![ulb_core::agent::ToolCall {
                        id: "immer".to_owned(),
                        name: "ai_agent.status".to_owned(),
                        arguments: json!({}),
                    }],
                    usage: Usage { input: 1, output: 1 },
                })
            })
        }
    }
    let always = Arc::new(Always(Mutex::new(0)));
    provider::install(always.clone());
    send(&app, &user, "Hör nie auf.").await;
    let steps = ulb_core::agent::MAX_TOOL_STEPS;
    assert_eq!(*always.0.lock().unwrap(), steps + 1);
    let id = user.id;
    let calls: Option<i64> =
        db::query!("SELECT count(*) FROM ai_agent_turns WHERE user_id = {id} AND kind = 'tool.call'")
            .scalar()
            .await
            .unwrap();
    assert_eq!(calls, Some(i64::try_from(steps).unwrap()));
}
