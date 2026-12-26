//! Bundle `ai-agent`, slice 5 (#826, CHT-09.4, `okf/architecture/
//! ai-agent-proposals.md`, abuse A20 to A27): a writing tool call is stored
//! as a card; a person who may run the command confirms it, and it runs once,
//! as that person, within 24 hours; the agent itself cannot decide a card.
//!
//! The provider is a fake installed through `provider::install`, process-wide,
//! so every test holds [`PROVIDER`]. The fixture commands `proposal_fixture.*`
//! exist only in this test binary.

mod doors;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use app::bundles::ai_agent::answer::{PROPOSED_NOTE, TOO_MANY_PROPOSALS};
use app::bundles::ai_agent::provider::{self, Provider, Request};
use app::bundles::ai_agent::{proposals, settings, tools};
use app::identity::account::AccountKind;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{BundleEntry, Call, Command, CommandFuture, CommandSpace, Method, SpaceFuture, SpaceOf};
use app::spaces::Space;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_ai_agent::cards::MAX_PENDING;
use ulb_bundle_ai_agent::rules::PROPOSAL_TTL_SECS;
use ulb_bundle_ai_agent::settings::{DEFAULT_DAILY_TOKENS, Settings};
use ulb_core::agent::{Reply, ToolCall, Usage};

const NAME: &str = "Robo";
const CONNECTION: &str = "llm-openai";
const WRITE: &str = "proposal_fixture.write";
const SOLO: &str = "proposal_fixture.solo";
const CONFIRM: &str = "ai_agent.proposals.confirm";
const REJECT: &str = "ai_agent.proposals.reject";
const SHOW: &str = "ai_agent.proposals.show";
/// A value that must never reach the log.
const MARKER: &str = "marker_p7z";
const USAGE: Usage = Usage { input: 100, output: 20 };

static PROVIDER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn exclusive() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = PROVIDER.lock().await;
    provider::uninstall();
    guard
}

type Respond = dyn Fn(usize) -> Reply + Send + Sync;

struct Fake {
    respond: Box<Respond>,
    requests: Mutex<Vec<Request>>,
}

impl Provider for Fake {
    fn complete<'a>(&'a self, request: Request) -> Pin<Box<dyn Future<Output = Result<Reply, String>> + Send + 'a>> {
        let mut requests = self.requests.lock().unwrap();
        let answer = (self.respond)(requests.len());
        requests.push(request);
        drop(requests);
        Box::pin(async move { Ok(answer) })
    }
}

/// Installs a provider that asks for `calls` once and then says "Vorgeschlagen.".
fn proposing(calls: Vec<(&'static str, Value)>) -> Arc<Fake> {
    let fake = Arc::new(Fake {
        respond: Box::new(move |at| {
            if at == 0 {
                Reply::Tools {
                    calls: calls
                        .iter()
                        .enumerate()
                        .map(|(index, (name, arguments))| ToolCall {
                            id: format!("call_{index}"),
                            name: (*name).to_owned(),
                            arguments: arguments.clone(),
                        })
                        .collect(),
                    usage: USAGE,
                }
            } else {
                Reply::Text {
                    text: "Vorgeschlagen.".to_owned(),
                    usage: USAGE,
                }
            }
        }),
        requests: Mutex::new(Vec::new()),
    });
    provider::install(fake.clone());
    fake
}

// --- The fixture bundle ---------------------------------------------------

const FIXTURE: &str = "proposal-fixture";
static WRITES: AtomicUsize = AtomicUsize::new(0);
/// Who ran the fixture's write last.
static LAST: AtomicU64 = AtomicU64::new(0);
/// The one account `mode: forbidden` lets through (0: nobody).
static ALLOWED: AtomicU64 = AtomicU64::new(0);
static FIXTURE_SPACE: AtomicU64 = AtomicU64::new(0);

inventory::submit! {
    BundleEntry { key: FIXTURE, depends_on: &[], description: "Fixture of tests/ai_agent_proposals.rs" }
}
inventory::submit! {
    Command {
        bundle: FIXTURE, name: WRITE, method: Method::Post, path: "/api/proposal-fixture/write",
        status: 200, description: "Writes in the fixture's space", input_schema: write_schema, run: fixture_write,
    }
}
inventory::submit! { CommandSpace { command: WRITE, space: SpaceOf::Object(fixture_space) } }
inventory::submit! {
    Command {
        bundle: FIXTURE, name: SOLO, method: Method::Post, path: "/api/proposal-fixture/solo",
        status: 200, description: "Writes for its caller, in no space", input_schema: solo_schema, run: fixture_write,
    }
}
inventory::submit! { CommandSpace { command: SOLO, space: SpaceOf::Instance } }

fn write_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "topic_id": { "type": "integer" },
            "mode": { "type": "string" },
            "note": { "type": "string" },
        },
        "additionalProperties": false,
    })
}

fn solo_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "mode": { "type": "string" }, "note": { "type": "string" } },
        "additionalProperties": false,
    })
}

fn fixture_space(_: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(Some(FIXTURE_SPACE.load(Ordering::SeqCst)).filter(|id| *id != 0)) })
}

fn fixture_write(call: Call) -> CommandFuture {
    Box::pin(async move {
        match call.input.get("mode").and_then(Value::as_str).unwrap_or_default() {
            "forbidden" if call.user.id != ALLOWED.load(Ordering::SeqCst) => laravel::abort!(403, "no right"),
            "invalid" => laravel::abort!(422, "bad input"),
            "missing" => laravel::abort!(404, "gone"),
            "broken" => laravel::abort!(500, "broken"),
            _ => {}
        }
        WRITES.fetch_add(1, Ordering::SeqCst);
        LAST.store(call.user.id, Ordering::SeqCst);
        Ok(json!({ "by": call.user.id }))
    })
}

// --- Setup ----------------------------------------------------------------

struct Fixture {
    space: Space,
    asker: User,
    other: User,
    outsider: User,
}

async fn kind(key: &str, owns_services: bool) -> OrgUnitKind {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: owns_services
    })
    .await
    .unwrap()
}

async fn join(unit: &OrgUnit, name: &str) -> User {
    let mut user = User::factory().create().await.unwrap();
    laravel::model::update!(user { name: name }).await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

async fn fixture() -> Fixture {
    let top = kind("directorate", false).await;
    let team_kind = kind("team", true).await;
    let root = create!(OrgUnit {
        parent_id: None::<u64>,
        kind_id: top.id,
        name: "Organisation"
    })
    .await
    .unwrap();
    let team = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: team_kind.id,
        name: "Team Discovery"
    })
    .await
    .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await
    .unwrap();
    FIXTURE_SPACE.store(space.id, Ordering::SeqCst);
    ALLOWED.store(0, Ordering::SeqCst);
    Fixture {
        asker: join(&team, "Adalinde").await,
        other: join(&team, "Gretchen").await,
        outsider: User::factory().create().await.unwrap(),
        space,
    }
}

async fn configure(allow_list: &[&str]) {
    let by = User::factory().create().await.unwrap();
    settings::persist(
        by.id,
        &Settings {
            name: NAME.to_owned(),
            enabled: true,
            provider: "openai".to_owned(),
            model: "gpt-5".to_owned(),
            instructions: "Antworte knapp.".to_owned(),
            allow_list: allow_list.iter().map(|name| (*name).to_owned()).collect(),
            daily_tokens: DEFAULT_DAILY_TOKENS,
        },
    )
    .await
    .unwrap();
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ({CONNECTION}, 'V2', {now}, {now})
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to"
    )
    .statement()
    .await
    .unwrap();
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// Mentions the agent in the space as `user`; the answer job runs inside.
async fn mention(app: &Application, user: &User, space: &Space) {
    app.post(format!("/api/spaces/{}/chat/messages", space.id))
        .acting_as(user)
        .json(json!({ "body": format!("@{NAME} bitte schreiben") }))
        .await
        .assert_created();
}

/// Writes to the agent in the private conversation; the answer job runs inside.
async fn say_privately(app: &Application, user: &User) {
    let (status, body) = doors::rest(
        app,
        user,
        command("ai_agent.conversation.send"),
        &json!({ "body": "bitte schreiben" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
}

async fn cards(app: &Application, user: &User, space: Option<&Space>) -> (u16, Value) {
    let input = space.map_or_else(|| json!({}), |space| json!({ "space": space.id }));
    doors::rest(app, user, command(SHOW), &input).await
}

async fn decide(app: &Application, user: &User, name: &str, id: u64) -> (u16, Value) {
    doors::rest(app, user, command(name), &json!({ "id": id })).await
}

/// The status of a refusal.
fn refused_status(result: laravel::Result<Value>) -> u16 {
    result.expect_err("refused").status().as_u16()
}

async fn only_card_of(user: &User) -> u64 {
    let id = user.id;
    let rows: Vec<i64> = db::query!("SELECT id FROM ai_agent_proposals WHERE user_id = {id} ORDER BY id")
        .select()
        .await
        .unwrap()
        .iter()
        .map(|row| row.try_get::<i64>("id").unwrap())
        .collect();
    assert_eq!(rows.len(), 1, "one card: {rows:?}");
    u64::try_from(rows[0]).unwrap()
}

async fn state_of(id: u64) -> (String, Option<i32>) {
    let row = db::query!("SELECT state, status FROM ai_agent_proposals WHERE id = {id}")
        .select()
        .await
        .unwrap()
        .remove(0);
    (row.try_get("state").unwrap(), row.try_get("status").unwrap())
}

async fn backdate(id: u64, seconds: i64) {
    db::query!(
        "UPDATE ai_agent_proposals SET created_at = created_at - make_interval(secs => {seconds}) WHERE id = {id}"
    )
    .statement()
    .await
    .unwrap();
}

async fn logged(kind: &str) -> i64 {
    db::query!("SELECT count(*) FROM ai_agent_turns WHERE kind = {kind}")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap_or_default()
}

async fn whole_log() -> String {
    let text: Option<String> =
        db::query!("SELECT string_agg(kind || ' ' || detail::text, E'\\n' ORDER BY id) FROM ai_agent_turns")
            .scalar()
            .await
            .unwrap();
    text.unwrap_or_default()
}

/// A proposal of the room, made by a mention of `asker`.
async fn proposed_in_room(app: &Application, f: &Fixture, input: Value) -> u64 {
    configure(&[WRITE, SOLO]).await;
    proposing(vec![(WRITE, input)]);
    mention(app, &f.asker, &f.space).await;
    only_card_of(&f.asker).await
}

// --- A card is made, shown and never runs (A20, A23, A26) ---------------

#[laravel::test]
async fn a_write_call_in_a_room_is_stored_as_a_card_that_everyone_there_sees_and_nothing_runs(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let before = WRITES.load(Ordering::SeqCst);
    let id = proposed_in_room(&app, &f, json!({ "note": MARKER })).await;
    assert_eq!(WRITES.load(Ordering::SeqCst), before, "nothing ran");
    assert_eq!(state_of(id).await, ("pending".to_owned(), None));
    for reader in [&f.asker, &f.other] {
        let (status, body) = cards(&app, reader, Some(&f.space)).await;
        assert_eq!(status, 200, "{body}");
        let list = body["cards"].as_array().unwrap();
        assert_eq!(list.len(), 1, "{body}");
        assert_eq!(list[0]["id"], id);
        assert_eq!(list[0]["command"], WRITE);
        assert_eq!(list[0]["state"], "pending");
        assert_eq!(list[0]["input"]["note"], MARKER, "the card shows its arguments");
        assert_eq!(list[0]["can_decide"], true);
        assert_eq!(list[0]["mine"], reader.id == f.asker.id);
    }
    assert_eq!(
        cards(&app, &f.outsider, Some(&f.space)).await.0,
        404,
        "a space they do not see"
    );
    let (_, private) = cards(&app, &f.asker, None).await;
    assert_eq!(
        private["cards"].as_array().unwrap().len(),
        0,
        "a room card is not in the private list"
    );
    assert_eq!(logged("proposal.created").await, 1);
    assert!(!whole_log().await.contains(MARKER), "the log keeps no argument values");
}

#[laravel::test]
async fn a_write_call_in_the_private_conversation_is_a_card_only_its_asker_sees(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    configure(&[SOLO]).await;
    proposing(vec![(SOLO, json!({ "note": MARKER }))]);
    say_privately(&app, &f.asker).await;
    let id = only_card_of(&f.asker).await;
    let (status, body) = cards(&app, &f.asker, None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["cards"][0]["id"], id);
    assert_eq!(body["cards"][0]["space_id"], Value::Null);
    let (_, others) = cards(&app, &f.other, None).await;
    assert_eq!(
        others["cards"].as_array().unwrap().len(),
        0,
        "another person's list is empty"
    );
    // The same answer for a card that is not there and one that is not theirs.
    let missing = decide(&app, &f.other, CONFIRM, id + 1000).await;
    let foreign = decide(&app, &f.other, CONFIRM, id).await;
    assert_eq!(foreign.0, 404, "{foreign:?}");
    assert_eq!(missing.0, foreign.0);
    assert_eq!(decide(&app, &f.other, REJECT, id).await.0, 404);
    assert_eq!(state_of(id).await.0, "pending");
    // Its asker reaches it: the private card is theirs.
    let own = decide(&app, &f.asker, REJECT, id).await;
    assert_eq!(own.0, 200, "{own:?}");
    assert_eq!(state_of(id).await.0, "rejected");
}

#[laravel::test]
async fn a_room_does_not_get_a_card_for_a_command_of_no_space(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    configure(&[WRITE, SOLO]).await;
    proposing(vec![(SOLO, json!({}))]);
    mention(&app, &f.asker, &f.space).await;
    let rows = db::query!("SELECT count(*) FROM ai_agent_proposals")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(
        rows,
        Some(0),
        "a command of the instance is only proposed in the private conversation"
    );
}

// --- Confirming (A20, A21) ------------------------------------------------

#[laravel::test]
async fn confirming_runs_the_command_once_as_the_confirming_person_req_cht_09_4_860a(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let before = WRITES.load(Ordering::SeqCst);
    let (status, body) = decide(&app, &f.other, CONFIRM, id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["state"], "confirmed");
    assert_eq!(WRITES.load(Ordering::SeqCst), before + 1);
    assert_eq!(
        LAST.load(Ordering::SeqCst),
        f.other.id,
        "as the confirmer, not as the asker"
    );
    assert_eq!(state_of(id).await, ("confirmed".to_owned(), Some(200)));
    let by: Option<i64> = db::query!("SELECT decided_by FROM ai_agent_proposals WHERE id = {id}")
        .scalar()
        .await
        .unwrap();
    assert_eq!(by, Some(i64::try_from(f.other.id).unwrap()));
    // Once: no second run, by anyone, and no rejection afterwards.
    for (user, name) in [(&f.other, CONFIRM), (&f.asker, CONFIRM), (&f.asker, REJECT)] {
        assert_eq!(decide(&app, user, name, id).await.0, 409);
    }
    assert_eq!(WRITES.load(Ordering::SeqCst), before + 1);
    let (_, shown) = cards(&app, &f.asker, Some(&f.space)).await;
    assert_eq!(shown["cards"][0]["state"], "confirmed");
    assert_eq!(shown["cards"][0]["can_decide"], false);
    assert_eq!(logged("proposal.confirmed").await, 1);
}

#[laravel::test]
async fn two_requests_at_once_run_the_command_exactly_once(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let before = WRITES.load(Ordering::SeqCst);
    let (a, b) = tokio::join!(decide(&app, &f.asker, CONFIRM, id), decide(&app, &f.other, CONFIRM, id));
    let mut statuses = [a.0, b.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409], "{a:?} {b:?}");
    assert_eq!(WRITES.load(Ordering::SeqCst), before + 1);
}

#[laravel::test]
async fn the_agent_cannot_confirm_or_reject_a_card_it_has_no_such_tool(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    configure(&[WRITE, CONFIRM, REJECT, SHOW]).await;
    let names: Vec<&str> = tools::tools_for(&f.asker)
        .await
        .unwrap()
        .into_iter()
        .map(|tool| tool.name)
        .collect();
    assert!(names.contains(&SHOW) && names.contains(&WRITE), "{names:?}");
    assert!(!names.contains(&CONFIRM) && !names.contains(&REJECT), "{names:?}");
    let _ = &app;
}

// --- Rights (A20, A24, A27) -----------------------------------------------

#[laravel::test]
async fn a_person_who_may_not_run_the_command_leaves_the_card_for_one_who_may(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({ "mode": "forbidden" })).await;
    ALLOWED.store(f.other.id, Ordering::SeqCst);
    let before = WRITES.load(Ordering::SeqCst);
    let refused = decide(&app, &f.asker, CONFIRM, id).await;
    assert_eq!(refused.0, 403, "{refused:?}");
    assert_eq!(state_of(id).await.0, "pending", "the card stays for someone who may");
    assert_eq!(WRITES.load(Ordering::SeqCst), before, "nothing ran");
    assert_eq!(logged("proposal.refused").await, 1);
    let (status, body) = decide(&app, &f.other, CONFIRM, id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(LAST.load(Ordering::SeqCst), f.other.id);
}

#[laravel::test]
async fn a_read_only_account_confirms_nothing_and_only_the_asker_rejects_for_it(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let reader = User::factory().of_kind(AccountKind::Technical).create().await.unwrap();
    assert!(reader.account_kind().read_only());
    let before = WRITES.load(Ordering::SeqCst);
    assert_eq!(
        refused_status(proposals::confirm(reader.clone(), id).await),
        404,
        "does not see the space"
    );
    // A read-only account that does see the space still may not confirm or reject.
    let space_id = f.space.id;
    let team: i64 = db::query!("SELECT team_id FROM spaces WHERE id = {space_id}")
        .scalar()
        .await
        .unwrap()
        .unwrap();
    create!(OrgUnitMember {
        org_unit_id: u64::try_from(team).unwrap(),
        user_id: reader.id
    })
    .await
    .unwrap();
    assert_eq!(refused_status(proposals::confirm(reader.clone(), id).await), 403);
    assert_eq!(refused_status(proposals::reject(&reader, id).await), 403);
    assert_eq!(state_of(id).await.0, "pending");
    assert_eq!(WRITES.load(Ordering::SeqCst), before);
    let shown = proposals::show(&reader, Some(f.space.id)).await.unwrap();
    assert_eq!(
        shown["cards"][0]["can_decide"], false,
        "no buttons for a person who may not"
    );
    assert_eq!(decide(&app, &f.asker, REJECT, id).await.0, 200, "the asker rejects");
}

#[laravel::test]
async fn a_command_the_agent_may_no_longer_use_is_not_confirmed(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let before = WRITES.load(Ordering::SeqCst);
    configure(&[SHOW]).await;
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 403, "off the allow-list");
    assert_eq!(state_of(id).await.0, "pending");
    assert_eq!(WRITES.load(Ordering::SeqCst), before);
}

#[laravel::test]
async fn a_command_that_fails_ends_the_card_as_failed_and_only_the_confirmer_hears_why(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({ "mode": "invalid" })).await;
    let (status, body) = decide(&app, &f.other, CONFIRM, id).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body.to_string().contains("bad input"),
        "the confirmer hears the refusal: {body}"
    );
    assert_eq!(state_of(id).await, ("failed".to_owned(), Some(422)));
    assert_eq!(decide(&app, &f.asker, CONFIRM, id).await.0, 409, "never retried");
    let (_, shown) = cards(&app, &f.asker, Some(&f.space)).await;
    assert_eq!(shown["cards"][0]["state"], "failed");
    assert_eq!(shown["cards"][0]["status"], 422);
    assert!(
        !shown.to_string().contains("bad input"),
        "the room sees the status, not the text"
    );
    assert_eq!(logged("proposal.failed").await, 1);
}

#[laravel::test]
async fn a_broken_command_ends_the_card_as_failed_too(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({ "mode": "broken" })).await;
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 500);
    assert_eq!(state_of(id).await, ("failed".to_owned(), Some(500)));
}

// --- Rejecting, expiry (A22) ----------------------------------------------

#[laravel::test]
async fn only_the_asker_rejects_a_card_and_then_nothing_runs_and_it_stays_rejected(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let before = WRITES.load(Ordering::SeqCst);
    assert_eq!(
        decide(&app, &f.other, REJECT, id).await.0,
        403,
        "who sees a card cannot burn it"
    );
    assert_eq!(state_of(id).await.0, "pending");
    let (_, shown) = cards(&app, &f.other, Some(&f.space)).await;
    assert_eq!(shown["cards"][0]["can_reject"], false);
    assert_eq!(shown["cards"][0]["can_decide"], true);
    let (_, own) = cards(&app, &f.asker, Some(&f.space)).await;
    assert_eq!(own["cards"][0]["can_reject"], true);
    let (status, body) = decide(&app, &f.asker, REJECT, id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(state_of(id).await.0, "rejected");
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 409);
    assert_eq!(decide(&app, &f.asker, CONFIRM, id).await.0, 409);
    assert_eq!(decide(&app, &f.asker, REJECT, id).await.0, 409);
    assert_eq!(WRITES.load(Ordering::SeqCst), before);
    assert_eq!(logged("proposal.rejected").await, 1);
    assert_eq!(decide(&app, &f.outsider, REJECT, id).await.0, 404);
}

#[laravel::test]
async fn a_card_whose_command_no_longer_addresses_its_room_is_not_confirmed(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let before = WRITES.load(Ordering::SeqCst);
    // The object the command addresses has moved to another space since.
    FIXTURE_SPACE.store(f.space.id + 1000, Ordering::SeqCst);
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 409);
    assert_eq!(state_of(id).await.0, "pending");
    assert_eq!(WRITES.load(Ordering::SeqCst), before);
    FIXTURE_SPACE.store(f.space.id, Ordering::SeqCst);
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 200);
}

#[laravel::test]
async fn a_command_that_answers_not_found_may_have_written_so_the_card_ends_as_failed(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({ "mode": "missing" })).await;
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 404);
    assert_eq!(state_of(id).await, ("failed".to_owned(), Some(404)));
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 409, "never retried");
}

#[laravel::test]
async fn after_twenty_four_hours_a_card_is_expired_and_neither_confirmed_nor_rejected(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let before = WRITES.load(Ordering::SeqCst);
    backdate(id, PROPOSAL_TTL_SECS).await;
    assert_eq!(decide(&app, &f.other, CONFIRM, id).await.0, 410);
    assert_eq!(decide(&app, &f.other, REJECT, id).await.0, 410);
    assert_eq!(WRITES.load(Ordering::SeqCst), before);
    assert_eq!(state_of(id).await.0, "pending", "expiry is read, never stored");
    let (_, shown) = cards(&app, &f.asker, Some(&f.space)).await;
    assert_eq!(shown["cards"][0]["state"], "expired");
    assert_eq!(shown["cards"][0]["can_decide"], false);
}

#[laravel::test]
async fn a_card_a_moment_before_it_expires_can_still_be_confirmed(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    backdate(id, PROPOSAL_TTL_SECS - 60).await;
    let (status, body) = decide(&app, &f.other, CONFIRM, id).await;
    assert_eq!(status, 200, "{body}");
}

// --- The list and the cap (A25) -------------------------------------------

#[laravel::test]
async fn at_most_twenty_proposals_wait_per_person_and_the_next_call_is_an_error(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let input = serde_json::Map::new();
    for at in 0..MAX_PENDING {
        let stored = proposals::store(f.asker.id, WRITE, &input, Some(f.space.id))
            .await
            .unwrap();
        assert!(stored.is_some(), "proposal {at}");
    }
    assert_eq!(proposals::store(f.asker.id, WRITE, &input, None).await.unwrap(), None);
    assert!(
        proposals::store(f.other.id, WRITE, &input, None)
            .await
            .unwrap()
            .is_some(),
        "another person has their own twenty"
    );
    // The model hears of it, and nothing more is stored.
    configure(&[WRITE]).await;
    let fake = proposing(vec![(WRITE, json!({}))]);
    mention(&app, &f.asker, &f.space).await;
    let requests = fake.requests.lock().unwrap().clone();
    let heard = format!("{requests:?}");
    assert!(
        heard.contains(TOO_MANY_PROPOSALS) && !heard.contains(PROPOSED_NOTE),
        "{heard}"
    );
    let id = f.asker.id;
    let count = db::query!("SELECT count(*) FROM ai_agent_proposals WHERE user_id = {id}")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(count, Some(i64::from(u32::try_from(MAX_PENDING).unwrap())));
}

#[laravel::test]
async fn parallel_calls_of_one_asker_never_store_more_than_twenty(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let input = serde_json::Map::new();
    let calls = (0..MAX_PENDING + 10).map(|_| proposals::store(f.asker.id, WRITE, &input, None));
    let stored = futures_util::future::join_all(calls)
        .await
        .into_iter()
        .filter(|result| result.as_ref().unwrap().is_some())
        .count();
    assert_eq!(i64::try_from(stored).unwrap(), MAX_PENDING);
    let _ = &app;
}

#[laravel::test]
async fn a_decided_card_does_not_count_against_the_twenty(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let input = serde_json::Map::new();
    let mut first = 0;
    for at in 0..MAX_PENDING {
        let id = proposals::store(f.asker.id, WRITE, &input, Some(f.space.id))
            .await
            .unwrap()
            .unwrap();
        if at == 0 {
            first = id;
        }
    }
    configure(&[WRITE]).await;
    assert_eq!(decide(&app, &f.asker, REJECT, first).await.0, 200);
    assert!(
        proposals::store(f.asker.id, WRITE, &input, None)
            .await
            .unwrap()
            .is_some()
    );
}

#[laravel::test]
async fn cards_older_than_seven_days_are_not_listed(app: Application) {
    let _provider = exclusive().await;
    let f = fixture().await;
    let id = proposed_in_room(&app, &f, json!({})).await;
    let week = 7 * 86_400;
    backdate(id, week - 60).await;
    assert_eq!(
        cards(&app, &f.asker, Some(&f.space)).await.1["cards"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    backdate(id, 120).await;
    assert_eq!(
        cards(&app, &f.asker, Some(&f.space)).await.1["cards"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}
