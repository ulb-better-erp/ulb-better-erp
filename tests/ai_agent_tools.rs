//! Bundle `ai-agent`, slice 3 (#824, CHT-09.3, CHT-09.4): the agent's tools
//! are registry commands. Offered: the admin's allow-list intersected with
//! the commands the asking person may run. A `GET` runs through
//! `registry::execute` with the asker's rights and answers what REST answers
//! that person; every other command only becomes a proposal and never runs.
//! Every call is logged without the values of its arguments or result. The
//! pure rules (`select_tools`, `route`) are tested in the bundle crate; the
//! doors of the commands themselves in `tests/registry.rs`.

mod doors;

use app::bundles::ai_agent::tools::{self, Outcome, ToolSpec};
use app::bundles::ai_agent::{MANAGE, settings};
use app::identity::account::AccountKind;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{self, BundleEntry, Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, limit};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::rate_limit::{self, Limit};
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_bundle_ai_agent::settings::{DEFAULT_DAILY_TOKENS, Settings};
use ulb_core::zone::data_access::READ_V2;

const STATUS: &str = "ai_agent.status";
const SHOW: &str = "ai_agent.settings.show";
const UPDATE: &str = "ai_agent.settings.update";
const DATASETS: &str = "bi_platform.datasets.index";
const DATASET: &str = "bi_platform.datasets.show";
/// A command name that is no longer registered.
const STALE: &str = "retired_bundle.gone";
/// A value that must never reach the log.
const MARKER: &str = "marker_q7z";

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

/// Makes `user` a member of `member_of` holding `keys` (a role of `root`) on `on`.
async fn grant(user: &User, member_of: &OrgUnit, keys: &[&str], on: &OrgUnit, root: &OrgUnit) {
    create!(OrgUnitMember {
        org_unit_id: member_of.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if keys.is_empty() {
        return;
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
}

/// A staff member of `member_of` holding `keys` on `on`.
async fn person(member_of: &OrgUnit, keys: &[&str], on: &OrgUnit, root: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    grant(&user, member_of, keys, on, root).await;
    user
}

/// A read-only (technical) account on the root holding `keys` there.
async fn read_only(keys: &[&str], root: &OrgUnit) -> User {
    let user = User::factory().of_kind(AccountKind::Technical).create().await.unwrap();
    assert!(user.account_kind().read_only(), "the fixture is read-only");
    grant(&user, root, keys, root, root).await;
    user
}

/// Stores the agent's settings as they are, past every check (stale names,
/// duplicates, unsorted, more than 200), as a direct write of the row does.
async fn configure(enabled: bool, allow_list: &[&str]) {
    let by = User::factory().create().await.unwrap();
    settings::persist(
        by.id,
        &Settings {
            name: "Robo".to_owned(),
            enabled,
            provider: "openai".to_owned(),
            model: "gpt-5".to_owned(),
            instructions: "Antworte knapp.".to_owned(),
            allow_list: allow_list.iter().map(|name| (*name).to_owned()).collect(),
            daily_tokens: DEFAULT_DAILY_TOKENS,
        },
    )
    .await
    .unwrap();
}

/// A configuration as an admin sends it over REST.
fn update_input(name: &str, instructions: &str) -> Value {
    json!({
        "name": name,
        "enabled": true,
        "provider": "openai",
        "model": "gpt-5",
        "instructions": instructions,
        "allow_list": [UPDATE, SHOW],
        "daily_tokens": DEFAULT_DAILY_TOKENS,
    })
}

fn command(name: &str) -> &'static Command {
    registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// The spec the agent must offer for `command`.
fn spec_of(command: &'static Command) -> ToolSpec {
    ToolSpec {
        name: command.name,
        description: command.description,
        input_schema: (command.input_schema)(),
        writes: command.method != Method::Get,
    }
}

async fn names(user: &User) -> Vec<&'static str> {
    tools::tools_for(user)
        .await
        .expect("tools")
        .into_iter()
        .map(|spec| spec.name)
        .collect()
}

async fn call(user: &User, name: &str, arguments: Value) -> Outcome {
    tools::call(user.clone(), name, arguments).await.expect("call")
}

/// What a person sees of an answer: the status, and the data of a success.
fn seen(outcome: &Outcome) -> (u16, Option<Value>) {
    match outcome {
        Outcome::Result(value) => (200, Some(value.clone())),
        Outcome::Error { status, .. } => (*status, None),
        other => panic!("not an answer of a read: {other:?}"),
    }
}

/// The same read over REST, as [`seen`] shows it.
async fn rest_seen(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Option<Value>) {
    let (status, body) = doors::rest(app, user, command(name), input).await;
    (status, (status == 200).then_some(body))
}

/// The read `name` through the tool and through REST must answer alike.
async fn assert_parity(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Option<Value>) {
    let tool = seen(&call(user, name, input.clone()).await);
    assert_eq!(tool, rest_seen(app, user, name, input).await, "{name} {input}");
    tool
}

/// Rows of `kind` in the agent's log.
async fn logged(kind: &str) -> i64 {
    db::query!("SELECT count(*) FROM ai_agent_turns WHERE kind = {kind}")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or_default()
}

/// The tool events of `user`, oldest first: kind and detail per line.
async fn tool_log(user: &User) -> Vec<(String, String)> {
    let id = user.id;
    let text: Option<String> = db::query!(
        "SELECT string_agg(kind || ' ' || detail::text, E'\\n' ORDER BY id)
         FROM ai_agent_turns WHERE user_id = {id} AND kind LIKE 'tool.%'"
    )
    .scalar()
    .await
    .expect("log");
    text.unwrap_or_default()
        .lines()
        .map(|line| {
            let (kind, detail) = line.split_once(' ').unwrap_or((line, ""));
            (kind.to_owned(), detail.to_owned())
        })
        .collect()
}

fn kinds(log: &[(String, String)]) -> Vec<&str> {
    log.iter().map(|(kind, _)| kind.as_str()).collect()
}

/// Stores the data class and owning team of service `reference`.
async fn service(reference: &str, class: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(class));
    values.insert("confidentiality_code".to_owned(), json!("V1"));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .unwrap();
}

async fn dataset(key: &str, sources: &[&str]) {
    let admin = User::factory().create().await.unwrap();
    let dataset = ulb_bundle_bi_platform::check(&ulb_bundle_bi_platform::DatasetInput {
        key: key.to_owned(),
        title: key.to_owned(),
        description: String::new(),
        sources: sources.iter().map(|source| (*source).to_owned()).collect(),
    })
    .unwrap();
    app::bundles::bi_platform::register(admin.id, &dataset).await.unwrap();
}

/// An open dataset (`MARKER`, V1) and one of team a (`team_a`, V2).
async fn datasets(org: &Org) {
    service("component:default/open", "V1", &org.team).await;
    service("component:default/team-a", "V2", &org.team).await;
    dataset(MARKER, &["component:default/open"]).await;
    dataset("team_a", &["component:default/team-a"]).await;
}

#[laravel::test]
async fn the_agent_offers_no_tools_while_it_is_off(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    assert_eq!(names(&member).await, Vec::<&str>::new(), "never configured");
    assert_eq!(call(&member, STATUS, json!({})).await, Outcome::UnknownTool);
    configure(false, &[STATUS, SHOW]).await;
    assert_eq!(names(&member).await, Vec::<&str>::new(), "switched off");
    assert_eq!(call(&member, STATUS, json!({})).await, Outcome::UnknownTool);
    configure(true, &[STATUS, SHOW]).await;
    assert_eq!(names(&member).await, [SHOW, STATUS], "switched on");
    assert_eq!(logged("tool.call").await, 0, "nothing ran while off");
}

#[laravel::test]
async fn the_tools_are_the_allow_list_the_person_may_run_sorted_and_once(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    let reader = read_only(&[MANAGE], &org.root).await;
    configure(true, &[STATUS, UPDATE, STALE, STATUS, SHOW]).await;
    let offered = tools::tools_for(&member).await.expect("tools");
    assert_eq!(
        offered,
        [
            spec_of(command(SHOW)),
            spec_of(command(UPDATE)),
            spec_of(command(STATUS))
        ],
        "sorted, once, the stale name skipped, the command's own description and schema"
    );
    assert!(offered[1].writes && !offered[0].writes && !offered[2].writes);
    assert_eq!(
        names(&reader).await,
        [SHOW, STATUS],
        "a read-only account gets GET commands only, whatever it holds"
    );
    configure(true, &[STALE]).await;
    assert_eq!(names(&member).await, Vec::<&str>::new(), "only a stale name");
}

#[laravel::test]
async fn a_tool_that_is_not_offered_runs_nothing(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    let reader = read_only(&[MANAGE], &org.root).await;
    configure(true, &[STATUS]).await;
    let changes = logged("settings.changed").await;
    let new = update_input("Zweiter", "Neu.");
    for (user, name) in [(&admin, UPDATE), (&admin, SHOW), (&admin, STALE), (&admin, "")] {
        assert_eq!(call(user, name, new.clone()).await, Outcome::UnknownTool, "{name}");
    }
    configure(true, &[STATUS, UPDATE]).await;
    assert_eq!(
        call(&reader, UPDATE, new.clone()).await,
        Outcome::UnknownTool,
        "allow-listed, but the account is read-only"
    );
    let stored = settings::load().await.expect("settings");
    assert_eq!((stored.name.as_str(), stored.allow_list.len()), ("Robo", 2));
    assert_eq!(
        logged("settings.changed").await,
        changes + 1,
        "only the test's own save"
    );
    assert_eq!(
        rest_seen(&app, &admin, SHOW, &json!({})).await.1.unwrap()["name"],
        "Robo"
    );
    assert_eq!(kinds(&tool_log(&admin).await), ["tool.refused"; 4]);
    assert_eq!(kinds(&tool_log(&reader).await), ["tool.refused"]);
    assert_eq!(logged("tool.call").await + logged("tool.proposed").await, 0);
}

#[laravel::test]
async fn a_read_answers_what_rest_answers_the_same_person(app: Application) {
    let org = org().await;
    datasets(&org).await;
    let member = person(&org.team, &[], &org.team, &org.root).await;
    let cleared = person(&org.team, &[READ_V2], &org.team, &org.root).await;
    configure(true, &[STATUS, DATASETS, DATASET]).await;
    for user in [&member, &cleared] {
        let (status, body) = assert_parity(&app, user, STATUS, &json!({})).await;
        assert_eq!(status, 200);
        assert_eq!(body.unwrap()["tools"], json!([STATUS, DATASETS, DATASET]));
    }
    let (_, few) = assert_parity(&app, &member, DATASETS, &json!({})).await;
    let (_, more) = assert_parity(&app, &cleared, DATASETS, &json!({})).await;
    let keys = |body: Option<Value>| -> Vec<String> {
        body.unwrap()["datasets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|dataset| dataset["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(keys(few), [MARKER], "the asker's rights, not more");
    assert_eq!(keys(more), [MARKER, "team_a"]);
    let shown = assert_parity(&app, &cleared, DATASET, &json!({ "key": "team_a" })).await;
    assert_eq!(shown.1.unwrap()["class"], "V2");
}

#[laravel::test]
async fn a_read_without_the_right_is_refused_as_rest_refuses_it(app: Application) {
    let org = org().await;
    datasets(&org).await;
    let member = person(&org.team, &[], &org.team, &org.root).await;
    configure(true, &[SHOW, DATASET]).await;
    let refused = call(&member, SHOW, json!({})).await;
    assert_eq!(seen(&refused), (403, None));
    assert_eq!(rest_seen(&app, &member, SHOW, &json!({})).await, (403, None));
    let Outcome::Error { message, .. } = refused else {
        unreachable!()
    };
    assert!(!message.contains("Antworte knapp"), "no data in the refusal: {message}");
    let hidden = call(&member, DATASET, json!({ "key": "team_a" })).await;
    let missing = call(&member, DATASET, json!({ "key": "team_b" })).await;
    assert_eq!(seen(&hidden), (404, None), "hidden answers like missing");
    assert_eq!(seen(&missing), (404, None));
    for key in ["team_a", "team_b"] {
        assert_parity(&app, &member, DATASET, &json!({ "key": key })).await;
    }
    assert_eq!(
        kinds(&tool_log(&member).await),
        ["tool.refused"; 5],
        "two more by the parity checks"
    );
}

#[laravel::test]
async fn input_the_schema_refuses_answers_as_rest(app: Application) {
    let org = org().await;
    datasets(&org).await;
    let member = person(&org.team, &[], &org.team, &org.root).await;
    configure(true, &[DATASET]).await;
    for input in [json!({ "key": 7 }), json!({ "key": "UPPER" })] {
        let (status, body) = assert_parity(&app, &member, DATASET, &input).await;
        assert_ne!(status, 200, "{input}: {body:?}");
    }
}

#[laravel::test]
async fn arguments_that_are_no_object_are_refused_with_422(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    configure(true, &[STATUS, UPDATE]).await;
    let bad = [json!(null), json!([]), json!(["a"]), json!("{}"), json!(1), json!(true)];
    for name in [STATUS, UPDATE] {
        for arguments in &bad {
            let outcome = call(&member, name, arguments.clone()).await;
            assert!(
                matches!(outcome, Outcome::Error { status: 422, .. }),
                "{name} {arguments}: {outcome:?}"
            );
        }
    }
    assert_eq!(kinds(&tool_log(&member).await), ["tool.refused"; 12]);
    assert_eq!(logged("tool.proposed").await, 0, "no proposal of a refused input");
}

#[laravel::test]
async fn a_write_is_a_proposal_and_never_runs_even_for_an_admin(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    configure(true, &[UPDATE, SHOW]).await;
    let changes = logged("settings.changed").await;
    let new = update_input("Zweiter", "Neu.");
    assert_eq!(
        call(&admin, UPDATE, new.clone()).await,
        Outcome::Proposal {
            command: UPDATE,
            input: new.as_object().cloned().unwrap()
        },
        "the arguments as sent"
    );
    let shown = rest_seen(&app, &admin, SHOW, &json!({})).await.1.unwrap();
    assert_eq!(
        (shown["name"].clone(), shown["instructions"].clone()),
        (json!("Robo"), json!("Antworte knapp."))
    );
    let Outcome::Result(through_tool) = call(&admin, SHOW, json!({})).await else {
        panic!("the admin reads the settings");
    };
    assert_eq!(through_tool, shown);
    assert_eq!(logged("settings.changed").await, changes, "nothing was saved");
    assert_eq!(kinds(&tool_log(&admin).await), ["tool.proposed", "tool.call"]);
}

/// One write command per account and minute, so a counted proposal shows.
fn with_one_write_a_minute() -> Application {
    app::testing::configure()
        .with_env("WRITE_LIMIT_PER_MINUTE", "1")
        .create()
}

#[laravel::test(app = with_one_write_a_minute)]
async fn a_proposal_is_no_write_and_counts_against_no_limit(app: Application) {
    let org = org().await;
    let admin = person(&org.root, &[MANAGE], &org.root, &org.root).await;
    configure(true, &[UPDATE]).await;
    for round in 0..3 {
        let outcome = call(&admin, UPDATE, update_input("Zweiter", "Neu.")).await;
        assert!(matches!(outcome, Outcome::Proposal { .. }), "{round}: {outcome:?}");
    }
    let quota = rate_limit::check(&limit::key(admin.id), Limit::per_minute(1))
        .await
        .expect("cache");
    assert_eq!(quota.map(|left| left.remaining()), Ok(1), "nothing counted");
    let put = command(UPDATE);
    let first = doors::rest(&app, &admin, put, &update_input("Dritter", "x")).await;
    assert_eq!(first.0, 200, "the one write of the minute: {}", first.1);
    let second = doors::rest(&app, &admin, put, &update_input("Vierter", "x")).await;
    assert_eq!(second.0, 429, "the limit is one: {}", second.1);
}

#[laravel::test]
async fn every_call_is_logged_by_kind_without_its_values(_app: Application) {
    let org = org().await;
    datasets(&org).await;
    let member = person(&org.team, &[], &org.team, &org.root).await;
    configure(true, &[DATASETS, DATASET, SHOW, UPDATE]).await;
    let Outcome::Result(index) = call(&member, DATASETS, json!({})).await else {
        panic!("the index runs");
    };
    assert!(index.to_string().contains(MARKER), "the result carries the marker");
    let calls = [
        (DATASET, json!({ "key": MARKER }), "tool.call"),
        (UPDATE, update_input(MARKER, MARKER), "tool.proposed"),
        (SHOW, json!({ "probe": MARKER }), "tool.refused"),
        ("no_such.tool", json!({ "probe": MARKER }), "tool.refused"),
        (DATASET, json!([MARKER]), "tool.refused"),
    ];
    for (name, arguments, _) in &calls {
        call(&member, name, arguments.clone()).await;
    }
    let log = tool_log(&member).await;
    let expected: Vec<&str> = std::iter::once("tool.call")
        .chain(calls.iter().map(|(_, _, kind)| *kind))
        .collect();
    assert_eq!(kinds(&log), expected, "one row per call");
    for ((_, detail), name) in log.iter().zip([DATASETS, DATASET, UPDATE, SHOW]) {
        assert!(detail.contains(name), "the detail names the tool: {detail}");
    }
    for (kind, detail) in &log {
        assert!(!detail.contains(MARKER), "{kind} leaks a value: {detail}");
    }
}

/// The `tools` of `ai_agent.status` for `user`.
async fn status_of(user: &User) -> Value {
    let value = registry::execute(command(STATUS), user.clone(), Map::new())
        .await
        .expect("status");
    value["tools"].clone()
}

#[laravel::test]
async fn the_status_lists_the_callers_tools(app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    let reader = read_only(&[], &org.root).await;
    assert_eq!(status_of(&member).await, json!([]), "never configured");
    configure(true, &[UPDATE, STATUS, SHOW]).await;
    assert_eq!(status_of(&member).await, json!(names(&member).await));
    assert_eq!(status_of(&member).await, json!([SHOW, UPDATE, STATUS]));
    assert_eq!(status_of(&reader).await, json!([SHOW, STATUS]), "read-only");
    let (code, rest) = doors::rest(&app, &member, command(STATUS), &json!({})).await;
    assert_eq!((code, rest["tools"].clone()), (200, json!([SHOW, UPDATE, STATUS])));
    configure(false, &[UPDATE, STATUS, SHOW]).await;
    assert_eq!(status_of(&member).await, json!([]), "switched off");
}

/// Every registered command, allow-listed: offered to a staff member, and
/// only the `GET` commands to a read-only account. Commands never for the
/// agent (they take a secret, PIPE-16) are left out:
/// `tests/bi_pipeline_secrets.rs` shows they are never offered.
async fn allow_everything() -> Vec<&'static Command> {
    let all: Vec<&'static Command> = registry::commands()
        .into_iter()
        .filter(|command| !registry::never_for_agent(command.name))
        .collect();
    let names: Vec<&str> = all.iter().map(|command| command.name).collect();
    configure(true, &names).await;
    all
}

#[laravel::test]
async fn every_command_is_offered_exactly_when_allowed_and_runnable(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    let reader = read_only(&[], &org.root).await;
    let all = allow_everything().await;
    let expected: Vec<ToolSpec> = all.iter().copied().map(spec_of).collect();
    assert_eq!(tools::tools_for(&member).await.expect("tools"), expected);
    let reads: Vec<ToolSpec> = expected.iter().filter(|spec| !spec.writes).cloned().collect();
    assert!(!reads.is_empty() && reads.len() < expected.len());
    assert_eq!(tools::tools_for(&reader).await.expect("tools"), reads);
    for command in all.iter().filter(|command| command.method != Method::Get) {
        assert_eq!(
            call(&reader, command.name, json!({})).await,
            Outcome::UnknownTool,
            "{}: not for a read-only account",
            command.name
        );
    }
}

#[laravel::test]
async fn every_read_runs_or_is_refused_and_every_write_is_never_run(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    let all = allow_everything().await;
    for command in &all {
        let outcome = call(&member, command.name, json!({})).await;
        let fits = if command.method == Method::Get {
            matches!(outcome, Outcome::Result(_) | Outcome::Error { .. })
        } else {
            matches!(outcome, Outcome::Proposal { .. } | Outcome::Error { .. })
        };
        assert!(fits, "{} ({:?}): {outcome:?}", command.name, command.method);
    }
    let log = tool_log(&member).await;
    assert_eq!(log.len(), all.len(), "one row per call");
    let writes = all.iter().filter(|command| command.method != Method::Get).count();
    let ran = kinds(&log).iter().filter(|kind| **kind == "tool.call").count();
    assert!(ran <= all.len() - writes, "only reads ran: {ran}");
}

/// A fixture bundle that exists only in this test binary: one `GET` that
/// answers and one that fails with a `500`.
const FIXTURE: &str = "agent-fixture";
const FIXTURE_OK: &str = "agent_fixture.ok";
const FIXTURE_BROKEN: &str = "agent_fixture.broken";

inventory::submit! {
    BundleEntry { key: FIXTURE, depends_on: &[], description: "Fixture of tests/ai_agent_tools.rs" }
}
inventory::submit! {
    Command {
        bundle: FIXTURE, name: FIXTURE_OK, method: Method::Get, path: "/api/agent-fixture/ok",
        status: 200, description: "Answers", input_schema: empty_schema, run: fixture_ok,
    }
}
inventory::submit! {
    Command {
        bundle: FIXTURE, name: FIXTURE_BROKEN, method: Method::Get, path: "/api/agent-fixture/broken",
        status: 200, description: "Fails with 500 on request", input_schema: broken_schema, run: fixture_broken,
    }
}
inventory::submit! { CommandSpace { command: FIXTURE_OK, space: SpaceOf::Instance } }
inventory::submit! { CommandSpace { command: FIXTURE_BROKEN, space: SpaceOf::Instance } }

fn empty_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn broken_schema() -> Value {
    json!({ "type": "object", "properties": { "boom": { "type": "boolean" } }, "additionalProperties": false })
}

fn fixture_ok(_: Call) -> CommandFuture {
    Box::pin(async { Ok(json!({ "ok": true })) })
}

/// Fails only when asked (`boom`), so generic tests over every command pass.
fn fixture_broken(call: Call) -> CommandFuture {
    Box::pin(async move {
        if call.input.get("boom") == Some(&Value::Bool(true)) {
            laravel::abort!(500, "database exploded");
        }
        Ok(json!({ "ok": true }))
    })
}

#[laravel::test]
async fn a_switched_off_bundle_offers_no_tools(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    configure(true, &[FIXTURE_OK, STATUS]).await;
    assert_eq!(names(&member).await, [FIXTURE_OK, STATUS], "on");
    registry::set_switch(FIXTURE, 0, false).await.expect("switch off");
    assert_eq!(names(&member).await, [STATUS], "off: no tool of the bundle");
    assert_eq!(call(&member, FIXTURE_OK, json!({})).await, Outcome::UnknownTool);
    assert_eq!(
        status_of(&member).await,
        json!([STATUS]),
        "the status lists no dead tool"
    );
    registry::set_switch(FIXTURE, 0, true).await.expect("switch on");
    assert_eq!(names(&member).await, [FIXTURE_OK, STATUS], "on again");
}

#[laravel::test]
async fn a_failing_call_is_logged_and_the_error_reaches_the_caller(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    configure(true, &[FIXTURE_BROKEN]).await;
    let error = tools::call(member.clone(), FIXTURE_BROKEN, json!({ "boom": true }))
        .await
        .expect_err("a 500 is an error");
    assert_eq!(error.status().as_u16(), 500);
    let log = tool_log(&member).await;
    assert_eq!(kinds(&log), ["tool.failed"]);
    assert!(
        log[0].1.contains(FIXTURE_BROKEN) && log[0].1.contains("500"),
        "{}",
        log[0].1
    );
    assert!(!log[0].1.contains("exploded"), "the message stays out of the log");
}

#[laravel::test]
async fn an_unknown_name_the_model_made_up_never_reaches_the_log(_app: Application) {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    configure(true, &[STATUS]).await;
    let made_up = "Mueller.IBAN.DE89 3704 0044 0532 0130 00";
    for name in [made_up, "ABC", "a-b", "x".repeat(97).as_str(), ""] {
        assert_eq!(call(&member, name, json!({})).await, Outcome::UnknownTool);
    }
    assert_eq!(call(&member, "no_such.tool", json!({})).await, Outcome::UnknownTool);
    let log = tool_log(&member).await;
    assert_eq!(log.len(), 6);
    for (_, detail) in &log[..5] {
        assert!(detail.contains("\"tool\": null"), "no name text: {detail}");
        assert!(!detail.contains("IBAN") && !detail.contains("xxxx"), "{detail}");
    }
    assert!(
        log[0].1.contains(&format!("\"length\": {}", made_up.chars().count())),
        "{}",
        log[0].1
    );
    assert!(
        log[5].1.contains("no_such.tool"),
        "a name shaped like a command is kept: {}",
        log[5].1
    );
    let longest = "a".repeat(96);
    call(&member, &longest, json!({})).await;
    assert!(
        tool_log(&member).await[6].1.contains(&longest),
        "96 characters still fit"
    );
}
