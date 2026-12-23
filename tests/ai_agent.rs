//! Bundle `ai-agent`, slice 2 (#823, CHT-09.5, CHT-09.7): the admin's
//! configuration, the append-only event log `ai_agent_turns` and the tokens
//! per person and UTC day. The pure rules are tested in the bundle crate
//! (`crates/bundles/ai-agent/src/settings_tests.rs`); both doors of the new
//! commands are covered by the generic registry tests.

use app::bundles::ai_agent::{MANAGE, audit, usage};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use ulb_bundle_ai_agent::settings::{DEFAULT_DAILY_TOKENS, MIN_DAILY_TOKENS};

const SETTINGS: &str = "/api/ai-agent/settings";
const STATUS: &str = "/api/ai-agent/status";
const DAY: i64 = 86_400;
/// A UTC day (2025-12-19).
const SOME_DAY: i64 = 20_441;

struct Org {
    root: OrgUnit,
    team: OrgUnit,
}

async fn unit(parent: Option<&OrgUnit>, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: name,
        label: name,
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .unwrap()
}

async fn org() -> Org {
    let root = unit(None, "wurzel").await;
    let team = unit(Some(&root), "team-a").await;
    Org { root, team }
}

/// A member of `member_of` holding `keys` (a role of the root) on `on`.
async fn person(member_of: &OrgUnit, keys: &[&str], on: &OrgUnit, root: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: member_of.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if keys.is_empty() {
        return user;
    }
    let role = create!(Role {
        org_unit_id: root.id,
        name: format!("rolle_{}", user.id)
    })
    .await
    .unwrap();
    for key in keys {
        create!(RolePermission {
            role_id: role.id,
            permission: *key
        })
        .await
        .unwrap();
    }
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: on.id
    })
    .await
    .unwrap();
    user
}

fn body_of(response: &laravel::testing::TestResponse) -> Value {
    if response.text().is_empty() {
        Value::Null
    } else {
        response.json()
    }
}

async fn get(app: &Application, user: &User, path: &str) -> (u16, Value) {
    let response = app.get(path).acting_as(user).header("accept", "application/json").await;
    (response.status().as_u16(), body_of(&response))
}

async fn put(app: &Application, user: &User, input: &Value) -> (u16, Value) {
    let response = app
        .put(SETTINGS)
        .acting_as(user)
        .header("accept", "application/json")
        .json(input.clone())
        .await;
    (response.status().as_u16(), body_of(&response))
}

/// A configuration that passes, switched on, as the admin sends it.
fn input() -> Value {
    json!({
        "name": "Robo",
        "enabled": true,
        "provider": "openai",
        "model": "gpt-5",
        "instructions": "Antworte knapp.",
        "allow_list": ["ai_agent.status"],
        "daily_tokens": DEFAULT_DAILY_TOKENS,
    })
}

fn changed(field: &str, value: Value) -> Value {
    let mut input = input();
    input[field] = value;
    input
}

/// The caller's view of the agent.
async fn status(app: &Application, user: &User) -> Value {
    let (code, body) = get(app, user, STATUS).await;
    assert_eq!(code, 200, "{body}");
    body
}

async fn turns(kind: &str) -> i64 {
    db::query!("SELECT count(*) FROM ai_agent_turns WHERE kind = {kind}")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or_default()
}

async fn turns_of(user: &User, kind: &str) -> i64 {
    let id = user.id;
    db::query!("SELECT count(*) FROM ai_agent_turns WHERE kind = {kind} AND user_id = {id}")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or_default()
}

fn refused_with(result: laravel::Result<u64>, status: u16, what: &str) {
    let error = result.expect_err(what);
    assert_eq!(error.status().as_u16(), status, "{what}: {error}");
}

fn at(unix_secs: i64) -> Timestamp {
    Timestamp::from_second(unix_secs).expect("a valid time")
}

#[laravel::test]
async fn the_settings_need_the_key_on_the_root(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let lead = person(&org.team, &[MANAGE], &org.team, &org.root).await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    for user in [&lead, &member] {
        assert_eq!(
            get(&app, user, SETTINGS).await.0,
            403,
            "read without the key on the root"
        );
        assert_eq!(
            put(&app, user, &input()).await.0,
            403,
            "write without the key on the root"
        );
    }
    assert_eq!(turns("settings.changed").await, 0, "a refused write logs nothing");
    let (code, body) = put(&app, &admin, &input()).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(get(&app, &admin, SETTINGS).await, (200, input()));
    assert_eq!(
        status(&app, &member).await["name"],
        "Robo",
        "the refusals changed nothing"
    );
}

#[laravel::test]
async fn before_any_save_the_agent_is_off_with_the_default_limit(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    let (code, settings) = get(&app, &admin, SETTINGS).await;
    assert_eq!(code, 200, "{settings}");
    assert_eq!(settings["enabled"], false);
    assert_eq!(settings["daily_tokens"], DEFAULT_DAILY_TOKENS);
    assert_eq!(settings["allow_list"], json!([]));
    let shown = status(&app, &member).await;
    assert_eq!(shown["enabled"], false);
    assert_eq!(shown["name"], Value::Null);
    assert_eq!(shown["tokens_left_today"], DEFAULT_DAILY_TOKENS);
}

#[laravel::test]
async fn an_update_is_checked_normalised_and_shown(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    let mut sent = input();
    sent["name"] = json!("  Robo \n");
    sent["model"] = json!(" gpt-5 ");
    sent["allow_list"] = json!(["ai_agent.status", "ai_agent.status"]);
    sent["daily_tokens"] = json!(MIN_DAILY_TOKENS);
    let expected = changed("daily_tokens", json!(MIN_DAILY_TOKENS));
    assert_eq!(put(&app, &admin, &sent).await, (200, expected.clone()));
    assert_eq!(get(&app, &admin, SETTINGS).await, (200, expected));
    let shown = status(&app, &member).await;
    assert_eq!(shown["enabled"], true);
    assert_eq!(shown["name"], "Robo");
    assert_eq!(shown["tokens_left_today"], MIN_DAILY_TOKENS);
}

#[laravel::test]
async fn a_refused_update_changes_nothing(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    assert_eq!(put(&app, &admin, &input()).await.0, 200);
    for (field, value) in [
        ("name", json!("Robo!")),
        ("provider", json!("Open AI")),
        ("daily_tokens", json!(MIN_DAILY_TOKENS - 1)),
        ("provider", json!("")),
        ("allow_list", json!(["Ai_Agent.Status"])),
        ("allow_list", json!(["ai_agent.status", "no_such_bundle.command"])),
    ] {
        let (code, body) = put(&app, &admin, &changed(field, value.clone())).await;
        assert_eq!(code, 422, "{field} {value}: {body}");
    }
    assert_eq!(get(&app, &admin, SETTINGS).await, (200, input()));
    assert_eq!(turns("settings.changed").await, 1, "only the saved update is logged");
}

#[laravel::test]
async fn switched_off_the_agent_shows_no_name(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    assert_eq!(put(&app, &admin, &input()).await.0, 200);
    let off = changed("enabled", json!(false));
    assert_eq!(put(&app, &admin, &off).await, (200, off.clone()));
    let shown = status(&app, &member).await;
    assert_eq!(shown["enabled"], false);
    assert_eq!(shown["name"], Value::Null);
    assert_eq!(shown["tokens_left_today"], DEFAULT_DAILY_TOKENS);
}

#[laravel::test]
async fn every_saved_update_is_logged_with_its_actor(app: Application) {
    let org = org().await;
    let first = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let second = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    assert_eq!(put(&app, &first, &input()).await.0, 200);
    assert_eq!(turns_of(&first, "settings.changed").await, 1);
    assert_eq!(turns_of(&second, "settings.changed").await, 0);
    assert_eq!(put(&app, &second, &changed("enabled", json!(false))).await.0, 200);
    assert_eq!(put(&app, &second, &input()).await.0, 200);
    assert_eq!(turns_of(&first, "settings.changed").await, 1);
    assert_eq!(turns_of(&second, "settings.changed").await, 2);
    assert_eq!(get(&app, &first, SETTINGS).await.0, 200);
    assert_eq!(turns("settings.changed").await, 3, "a read logs nothing");
}

#[laravel::test]
async fn an_event_is_stored_with_its_detail(_app: Application) {
    let user = User::factory().create().await.unwrap();
    audit::record(user.id, "turn", json!({ "request": "hallo", "steps": 3 }))
        .await
        .expect("record");
    assert_eq!(turns_of(&user, "turn").await, 1);
    let id = user.id;
    let steps: Option<i64> =
        db::query!("SELECT (detail->>'steps')::bigint FROM ai_agent_turns WHERE user_id = {id} AND kind = 'turn'")
            .scalar()
            .await
            .expect("detail");
    assert_eq!(steps, Some(3));
}

#[laravel::test]
async fn events_are_never_changed_or_deleted(_app: Application) {
    let user = User::factory().create().await.unwrap();
    audit::record(user.id, "turn", json!({})).await.expect("record");
    for statement in [
        "UPDATE ai_agent_turns SET kind = 'forged'",
        "UPDATE ai_agent_turns SET tokens = 0",
        "DELETE FROM ai_agent_turns",
        "TRUNCATE ai_agent_turns CASCADE",
    ] {
        let result = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await).await;
        let error = result.expect_err("refused");
        assert!(error.to_string().contains("append-only"), "{statement}: {error}");
    }
    assert_eq!(turns_of(&user, "turn").await, 1);
}

#[laravel::test]
async fn exactly_the_limit_may_be_charged_and_a_refusal_charges_nothing(app: Application) {
    // One clock for the whole test: the budget counts per UTC day.
    app.freeze_time();
    let user = User::factory().create().await.unwrap();
    assert_eq!(
        usage::charge(user.id, DEFAULT_DAILY_TOKENS - 3).await.expect("within"),
        3
    );
    refused_with(usage::charge(user.id, 4).await, 429, "one more than is left");
    assert_eq!(
        status(&app, &user).await["tokens_left_today"],
        3,
        "the refusal charged nothing"
    );
    assert_eq!(usage::charge(user.id, 3).await.expect("exactly what is left"), 0);
    refused_with(usage::charge(user.id, 1).await, 429, "nothing left");
    assert_eq!(status(&app, &user).await["tokens_left_today"], 0);
}

#[laravel::test]
async fn the_admins_limit_applies_and_tokens_left_never_go_below_zero(app: Application) {
    // One clock for the whole test: the budget counts per UTC day.
    app.freeze_time();
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let user = User::factory().create().await.unwrap();
    assert_eq!(
        usage::charge(user.id, MIN_DAILY_TOKENS + 500)
            .await
            .expect("within the default"),
        DEFAULT_DAILY_TOKENS - MIN_DAILY_TOKENS - 500
    );
    assert_eq!(
        put(&app, &admin, &changed("daily_tokens", json!(MIN_DAILY_TOKENS)))
            .await
            .0,
        200
    );
    assert_eq!(
        status(&app, &user).await["tokens_left_today"],
        0,
        "used more than the new limit"
    );
    refused_with(usage::charge(user.id, 1).await, 429, "over the new limit");
    assert_eq!(
        usage::charge(admin.id, MIN_DAILY_TOKENS)
            .await
            .expect("exactly the new limit"),
        0
    );
    refused_with(usage::charge(admin.id, 1).await, 429, "one over the new limit");
}

#[laravel::test]
async fn a_new_utc_day_starts_at_zero(app: Application) {
    let user = User::factory().create().await.unwrap();
    app.travel_to(at(SOME_DAY * DAY));
    assert_eq!(
        usage::charge(user.id, DEFAULT_DAILY_TOKENS - 1)
            .await
            .expect("first second"),
        1
    );
    app.travel_to(at(SOME_DAY * DAY + DAY - 1));
    assert_eq!(usage::charge(user.id, 1).await.expect("last second, same day"), 0);
    refused_with(usage::charge(user.id, 1).await, 429, "still the same day");
    app.travel_to(at((SOME_DAY + 1) * DAY));
    assert_eq!(status(&app, &user).await["tokens_left_today"], DEFAULT_DAILY_TOKENS);
    assert_eq!(
        usage::charge(user.id, DEFAULT_DAILY_TOKENS)
            .await
            .expect("the next day"),
        0
    );
}

#[laravel::test]
async fn persons_have_their_own_budget(app: Application) {
    // One clock for the whole test: the budget counts per UTC day.
    app.freeze_time();
    let first = User::factory().create().await.unwrap();
    let second = User::factory().create().await.unwrap();
    assert_eq!(
        usage::charge(first.id, DEFAULT_DAILY_TOKENS).await.expect("all of it"),
        0
    );
    refused_with(usage::charge(first.id, 1).await, 429, "first is used up");
    assert_eq!(status(&app, &second).await["tokens_left_today"], DEFAULT_DAILY_TOKENS);
    assert_eq!(
        usage::charge(second.id, 10).await.expect("second's own"),
        DEFAULT_DAILY_TOKENS - 10
    );
    assert_eq!(status(&app, &first).await["tokens_left_today"], 0);
}

#[laravel::test]
async fn parallel_charges_of_more_than_half_let_exactly_one_through(app: Application) {
    // One clock for the whole test: the budget counts per UTC day.
    app.freeze_time();
    let user = User::factory().create().await.unwrap();
    let half = DEFAULT_DAILY_TOKENS / 2 + 1;
    let results = app::testing::at_once((0..6).map(|_| usage::charge(user.id, half))).await;
    let passed: Vec<u64> = results
        .iter()
        .filter_map(|result| result.as_ref().ok().copied())
        .collect();
    assert_eq!(passed, [DEFAULT_DAILY_TOKENS - half], "exactly one of six");
    for result in results.into_iter().filter(Result::is_err) {
        refused_with(result, 429, "the others");
    }
    let left = DEFAULT_DAILY_TOKENS - half;
    assert_eq!(usage::charge(user.id, left).await.expect("the rest"), 0, "charged once");
}

#[laravel::test]
async fn parallel_charges_never_exceed_the_limit_in_total(app: Application) {
    // One clock for the whole test: the budget counts per UTC day.
    app.freeze_time();
    let user = User::factory().create().await.unwrap();
    let quarter = DEFAULT_DAILY_TOKENS / 4;
    let results = app::testing::at_once((0..10).map(|_| usage::charge(user.id, quarter))).await;
    assert_eq!(
        results.iter().filter(|result| result.is_ok()).count(),
        4,
        "four quarters fit"
    );
    let mut left: Vec<u64> = results
        .iter()
        .filter_map(|result| result.as_ref().ok().copied())
        .collect();
    left.sort_unstable();
    assert_eq!(left, [0, quarter, 2 * quarter, 3 * quarter]);
    refused_with(usage::charge(user.id, 1).await, 429, "all of it is used");
}

#[laravel::test]
async fn a_save_and_its_log_entry_stand_or_fall_together(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    assert_eq!(put(&app, &admin, &input()).await.0, 200);
    for statement in [
        "CREATE FUNCTION refuse_log() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'no log'; END $$",
        "CREATE TRIGGER refuse_log BEFORE INSERT ON ai_agent_turns FOR EACH ROW EXECUTE FUNCTION refuse_log()",
    ] {
        db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await)
            .await
            .expect("trigger");
    }
    let (code, _) = put(&app, &admin, &changed("name", json!("Zweiter"))).await;
    assert_ne!(code, 200, "a save that cannot be logged is refused");
    let (_, stored) = get(&app, &admin, SETTINGS).await;
    assert_eq!(stored["name"], "Robo", "the refused save changed nothing");
}

#[laravel::test]
async fn tokens_really_used_are_always_recorded_and_then_nothing_is_left(app: Application) {
    // One clock for the whole test: the budget counts per UTC day.
    app.freeze_time();
    let user = User::factory().create().await.unwrap();
    assert_eq!(
        usage::charge(user.id, DEFAULT_DAILY_TOKENS - 3).await.expect("within"),
        3
    );
    assert_eq!(usage::record(user.id, 5_000).await.expect("spent already"), 0);
    assert_eq!(status(&app, &user).await["tokens_left_today"], 0);
    refused_with(usage::charge(user.id, 1).await, 429, "the next request is refused");
    assert_eq!(usage::record(user.id, 0).await.expect("nothing more"), 0);
    let other = User::factory().create().await.unwrap();
    assert_eq!(
        usage::record(other.id, 10).await.expect("own budget"),
        DEFAULT_DAILY_TOKENS - 10
    );
}
