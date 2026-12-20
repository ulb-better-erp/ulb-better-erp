//! Bundle `bi-platform`, PIPE-16 slice 1: secrets for imports, managed by
//! authors on REST and MCP. Values are write-only (16.1), encrypted at rest
//! (16.2), never in any answer (16.3, the part without pipeline nodes), and
//! bound to a data class within the caller's clearance (16.5).

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{Command, Method};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::zone::data_access::{READ_V2, READ_V3};

const VIEW: &str = app::bundles::bi_platform::pipelines::VIEW;
const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;
const BUNDLE: &str = app::bundles::bi_platform::KEY;

const INDEX: &str = "bi_platform.secrets.index";
const STORE: &str = "bi_platform.secrets.store";
const DESTROY: &str = "bi_platform.secrets.destroy";

/// The longest value a secret may hold, in bytes.
const MAX_VALUE: usize = 8192;

/// A value no answer may ever carry.
const PLANTED: &str = "PLANTED-s3cr3t-9f4c1e7a";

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

/// Gives `user` a role on `at` holding `keys`.
async fn grant(user: &User, at: &OrgUnit, keys: &[&str]) {
    let role = create!(Role {
        org_unit_id: at.id,
        name: format!("rolle_{}_{}", user.id, at.id)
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
        org_unit_id: at.id
    })
    .await
    .unwrap();
}

/// A member of the root holding `keys` there.
async fn person(org: &Org, keys: &[&str]) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: org.root.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if !keys.is_empty() {
        grant(&user, &org.root, keys).await;
    }
    user
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Door {
    Rest,
    Mcp,
}

const DOORS: [Door; 2] = [Door::Rest, Door::Mcp];

/// One answer: the status REST answers (or MCP reports), the value, and
/// the whole answer as text, for scans.
struct Answer {
    status: u16,
    value: Value,
    raw: String,
}

/// The status and value of an MCP `tools/call` answer, as `doors::tool`
/// reads them.
fn mcp_answer(command: &Command, body: &Value) -> (u16, Value) {
    if body.get("error").is_some() {
        return (500, body["error"].clone());
    }
    let result = &body["result"];
    if result["isError"] == true {
        let status = result["structuredContent"]["status"].as_u64().unwrap_or_default();
        return (
            u16::try_from(status).unwrap_or_default(),
            result["structuredContent"].clone(),
        );
    }
    let text = result["content"][0]["text"].as_str().unwrap_or("null");
    (command.status, serde_json::from_str(text).unwrap_or(Value::Null))
}

async fn call(app: &Application, user: &User, door: Door, name: &str, input: &Value) -> Answer {
    let command = command(name);
    match door {
        Door::Rest => {
            let (status, value) = doors::rest(app, user, command, input).await;
            let raw = value.to_string();
            Answer { status, value, raw }
        }
        Door::Mcp => {
            let params = json!({ "name": command.name, "arguments": input });
            let (http, body) = doors::mcp(app, user, "tools/call", Some(command.name), params).await;
            assert_eq!(http, 200, "{name}: {body}");
            let (status, value) = mcp_answer(command, &body);
            Answer {
                status,
                value,
                raw: body.to_string(),
            }
        }
    }
}

fn secret(name: &str, class: &str, value: &str) -> Value {
    json!({ "name": name, "class": class, "secret_value": value })
}

async fn store(app: &Application, user: &User, door: Door, input: &Value) -> Answer {
    call(app, user, door, STORE, input).await
}

async fn destroy(app: &Application, user: &User, door: Door, name: &str) -> Answer {
    call(app, user, door, DESTROY, &json!({ "key": name })).await
}

async fn index(app: &Application, user: &User, door: Door) -> Answer {
    let answer = call(app, user, door, INDEX, &json!({})).await;
    assert_eq!(answer.status, 200, "{door:?} index: {}", answer.raw);
    assert!(answer.value.is_array(), "{door:?} index: {}", answer.raw);
    answer
}

/// The names in an index answer, in the order given.
fn names(answer: &Answer) -> Vec<String> {
    answer
        .value
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Stores a secret on REST and expects `200`.
async fn plant(app: &Application, user: &User, name: &str, class: &str, value: &str) {
    let answer = store(app, user, Door::Rest, &secret(name, class, value)).await;
    assert_eq!(answer.status, 200, "plant {name}: {}", answer.raw);
}

fn assert_hides(answer: &Answer, values: &[&str], what: &str) {
    for value in values {
        assert!(
            !answer.raw.contains(value),
            "{what}: the answer carries a value: {}",
            answer.raw
        );
    }
}

/// The answer of store: exactly name, class, who and when; never the value.
fn assert_stored(answer: &Answer, user: &User, name: &str, class: &str) {
    assert_eq!(answer.status, 200, "store {name}: {}", answer.raw);
    let object = answer.value.as_object().expect("an object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["class", "name", "updated_at", "updated_by"], "{}", answer.raw);
    assert_eq!(
        (object["name"].as_str(), object["class"].as_str()),
        (Some(name), Some(class))
    );
    assert_eq!(object["updated_by"].as_u64(), Some(user.id));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = object["updated_at"].as_u64().expect("unix seconds");
    assert!(at <= now + 5 && at + 300 >= now, "updated_at {at} is not now ({now})");
}

/// Create, list, replace, delete on one door; no answer carries a value.
async fn lifecycle(app: &Application, author: &User, door: Door) {
    let (first, second) = (format!("{PLANTED}-eins"), format!("{PLANTED}-zwei"));
    let created = store(app, author, door, &secret("ftp_password", "V1", &first)).await;
    assert_stored(&created, author, "ftp_password", "V1");
    let listed = index(app, author, door).await;
    assert_eq!(names(&listed), ["ftp_password"], "{door:?}");
    assert_eq!(listed.value[0]["class"], "V1");
    assert_eq!(listed.value[0]["updated_by"].as_u64(), Some(author.id));
    assert!(listed.value[0].get("value").is_none(), "{}", listed.raw);
    let replaced = store(app, author, door, &secret("ftp_password", "V1", &second)).await;
    assert_stored(&replaced, author, "ftp_password", "V1");
    let after = index(app, author, door).await;
    assert_eq!(names(&after), ["ftp_password"], "{door:?}: replaced, not added");
    let gone = destroy(app, author, door, "ftp_password").await;
    assert_eq!(gone.status, 200, "{door:?}: {}", gone.raw);
    assert_eq!(gone.value, json!({ "name": "ftp_password" }));
    let empty = index(app, author, door).await;
    assert_eq!(empty.value, json!([]), "{door:?}");
    let again = destroy(app, author, door, "ftp_password").await;
    assert_eq!(again.status, 404, "{door:?}: {}", again.raw);
    for (what, answer) in [
        ("create", &created),
        ("index", &listed),
        ("replace", &replaced),
        ("index after", &after),
        ("destroy", &gone),
        ("index empty", &empty),
        ("destroy missing", &again),
    ] {
        assert_hides(answer, &[&first, &second, PLANTED], what);
    }
}

/// An author creates, replaces and deletes a secret on REST and MCP; no
/// answer of either door returns its value.
#[laravel::test]
async fn an_author_manages_write_only_secrets_on_both_doors(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    for door in DOORS {
        lifecycle(&app, &author, door).await;
    }
}

/// The index is sorted by name and shows the replaced class.
#[laravel::test]
async fn the_index_is_sorted_by_name_and_a_replace_may_change_the_class(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    for name in ["zulu_token", "alpha_token", "mike_token"] {
        plant(&app, &author, name, "V1", PLANTED).await;
    }
    plant(&app, &author, "mike_token", "V2", PLANTED).await;
    for door in DOORS {
        let listed = index(&app, &author, door).await;
        assert_eq!(names(&listed), ["alpha_token", "mike_token", "zulu_token"]);
        assert_eq!(listed.value[1]["class"], "V2", "{}", listed.raw);
        assert_hides(&listed, &[PLANTED], "index");
    }
}

/// The stored column of `name` as text.
async fn stored(name: &str) -> String {
    let row: Option<(String,)> = db::query!("SELECT value::text FROM bi_pipeline_secrets WHERE name = {name}")
        .select_one_as()
        .await
        .expect("query");
    row.unwrap_or_else(|| panic!("no row for {name}")).0
}

/// The database alone reveals nothing: the column holds ciphertext, and a
/// replace with another value stores a new one.
#[laravel::test]
async fn values_are_encrypted_at_rest_req_pipe_16_2_ea37(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    let (first, second) = (format!("{PLANTED}-eins"), format!("{PLANTED}-zwei"));
    plant(&app, &author, "db_password", "V1", &first).await;
    let before = stored("db_password").await;
    assert!(!before.is_empty());
    assert!(!before.contains(PLANTED), "plain value at rest: {before}");
    plant(&app, &author, "db_password", "V1", &second).await;
    let after = stored("db_password").await;
    assert!(!after.contains(PLANTED), "plain value at rest: {after}");
    assert_ne!(before, after, "a replace stores a new ciphertext");
}

/// Every GET command of the bundle without path parameters.
fn bundle_reads() -> Vec<&'static Command> {
    app::registry::commands()
        .into_iter()
        .filter(|command| command.bundle == BUNDLE && command.method == Method::Get)
        .filter(|command| ulb_core::registry::path_params(command.path).is_empty())
        .collect()
}

/// Calls every read of the bundle on both doors as `user`; none answers
/// with the planted text.
async fn scan_reads(app: &Application, user: &User) {
    let reads = bundle_reads();
    assert!(
        reads.iter().any(|command| command.name == INDEX),
        "the secrets index is one of the reads"
    );
    for read in reads {
        for door in DOORS {
            let answer = call(app, user, door, read.name, &json!({})).await;
            assert_hides(&answer, &[PLANTED], &format!("{door:?} {}", read.name));
        }
    }
}

/// A value of 8193 bytes holding the planted text.
fn oversized() -> String {
    let mut value = PLANTED.to_owned();
    value.push_str(&"x".repeat(MAX_VALUE + 1 - PLANTED.len()));
    value
}

/// Every refusal of store, each with the planted text in the body.
fn refusals() -> Vec<(&'static str, Value, u16)> {
    vec![
        ("invalid name", secret("Bad Name!", "V1", PLANTED), 422),
        ("invalid class", secret("smtp_token", "V9", PLANTED), 422),
        ("value too long", secret("smtp_token", "V1", &oversized()), 422),
        ("class above clearance", secret("smtp_token", "V2", PLANTED), 403),
    ]
}

/// Refusals of store as `author` (no V2) and `nobody` (no author key) on
/// both doors; none echoes the value.
async fn scan_refusals(app: &Application, author: &User, nobody: &User) {
    for door in DOORS {
        for (what, input, status) in refusals() {
            let answer = store(app, author, door, &input).await;
            assert_eq!(answer.status, status, "{door:?} {what}: {}", answer.raw);
            assert_hides(&answer, &[PLANTED], &format!("{door:?} {what}"));
        }
        let answer = store(app, nobody, door, &secret("smtp_token", "V1", PLANTED)).await;
        assert_eq!(answer.status, 403, "{door:?} no rights: {}", answer.raw);
        assert_hides(&answer, &[PLANTED], &format!("{door:?} no rights"));
    }
}

/// A planted value appears in no read of the bundle and in no refusal of
/// store, on either door.
#[laravel::test]
async fn no_read_or_refusal_carries_a_planted_value(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    let nobody = person(&org, &[VIEW]).await;
    plant(&app, &author, "api_token", "V1", PLANTED).await;
    scan_reads(&app, &author).await;
    scan_reads(&app, &nobody).await;
    scan_refusals(&app, &author, &nobody).await;
    let listed = index(&app, &author, Door::Rest).await;
    assert_eq!(names(&listed), ["api_token"], "no refusal stored anything");
}

/// `body` as text with `name` replaced, to compare refusals of two names.
fn without(answer: &Answer, name: &str) -> (u16, String) {
    (answer.status, answer.raw.replace(name, "NAME"))
}

/// What a person without V2 meets at a V2 secret on `door`.
async fn below_clearance(app: &Application, author: &User, door: Door) {
    let listed = index(app, author, door).await;
    assert_eq!(names(&listed), ["open_token"], "{door:?}: the V2 secret is left out");
    let above = store(app, author, door, &secret("fresh_token", "V2", PLANTED)).await;
    assert_eq!(above.status, 403, "{door:?}: {}", above.raw);
    let before = stored("closed_token").await;
    let replace = store(app, author, door, &secret("closed_token", "V1", PLANTED)).await;
    assert_eq!(
        stored("closed_token").await,
        before,
        "{door:?}: a refused replace writes nothing"
    );
    assert_eq!(replace.status, 403, "{door:?} replace: {}", replace.raw);
    assert_eq!(
        without(&replace, "closed_token"),
        without(&above, "fresh_token"),
        "{door:?}: replacing above clearance answers as storing above it"
    );
    let hidden = destroy(app, author, door, "closed_token").await;
    let missing = destroy(app, author, door, "nothere_token").await;
    assert_eq!(hidden.status, 404, "{door:?}: {}", hidden.raw);
    assert_eq!(
        without(&hidden, "closed_token"),
        without(&missing, "nothere_token"),
        "{door:?}: hidden as missing"
    );
}

/// A secret has a data class; only persons cleared for it see, replace or
/// delete it.
#[laravel::test]
async fn only_persons_cleared_for_the_class_use_a_secret_req_pipe_16_5_ef3b(app: Application) {
    let org = org().await;
    let cleared = person(&org, &[AUTHOR, READ_V2]).await;
    let author = person(&org, &[AUTHOR]).await;
    plant(&app, &cleared, "open_token", "V1", PLANTED).await;
    plant(&app, &cleared, "closed_token", "V2", PLANTED).await;
    for door in DOORS {
        below_clearance(&app, &author, door).await;
    }
    for door in DOORS {
        let listed = index(&app, &cleared, door).await;
        assert_eq!(names(&listed), ["closed_token", "open_token"], "{door:?}");
        assert_eq!(listed.value[0]["class"], "V2");
    }
    let replaced = store(&app, &cleared, Door::Mcp, &secret("closed_token", "V2", "neu")).await;
    assert_stored(&replaced, &cleared, "closed_token", "V2");
    let gone = destroy(&app, &cleared, Door::Rest, "closed_token").await;
    assert_eq!(gone.status, 200, "{}", gone.raw);
}

/// The default zone admits at most V2: not even a V3 reader stores V3.
#[laravel::test]
async fn no_one_stores_a_v3_secret_outside_zone_v3(app: Application) {
    let org = org().await;
    let reader = person(&org, &[AUTHOR, READ_V2, READ_V3]).await;
    for door in DOORS {
        let answer = store(&app, &reader, door, &secret("v3_token", "V3", PLANTED)).await;
        assert_eq!(answer.status, 403, "{door:?}: {}", answer.raw);
        assert_hides(&answer, &[PLANTED], "V3");
    }
    assert_eq!(index(&app, &reader, Door::Rest).await.value, json!([]));
}

/// Without the author key on the root: an empty index, store and destroy
/// refused with `403`, whether the secret exists or not.
async fn refused_without_author(app: &Application, user: &User, what: &str) {
    for door in DOORS {
        let listed = index(app, user, door).await;
        assert_eq!(listed.value, json!([]), "{what} {door:?}");
        let answer = store(app, user, door, &secret("kept_token", "V1", PLANTED)).await;
        assert_eq!(answer.status, 403, "{what} {door:?} store: {}", answer.raw);
        for name in ["kept_token", "nothere_token"] {
            let answer = destroy(app, user, door, name).await;
            assert_eq!(answer.status, 403, "{what} {door:?} destroy {name}: {}", answer.raw);
        }
    }
}

#[laravel::test]
async fn secrets_need_the_author_key_on_the_root(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    plant(&app, &author, "kept_token", "V1", PLANTED).await;
    let viewer = person(&org, &[VIEW, READ_V2]).await;
    refused_without_author(&app, &viewer, "viewer").await;
    let on_a_team = person(&org, &[READ_V2]).await;
    grant(&on_a_team, &org.team, &[AUTHOR]).await;
    refused_without_author(&app, &on_a_team, "author on a team").await;
    let listed = index(&app, &author, Door::Rest).await;
    assert_eq!(names(&listed), ["kept_token"], "nothing changed");
}

/// Names and values at their limits: `(name, value length, status)`.
const LIMITS: [(&str, usize, u16); 10] = [
    ("abc", 1, 200),
    ("ab", 1, 422),
    ("a234567890123456789012345678901234567890", 1, 200),
    ("a2345678901234567890123456789012345678901", 1, 200),
    ("a23456789012345678901234567890123456789012", 1, 422),
    ("Abc", 1, 422),
    ("1abc", 1, 422),
    ("limit_value", MAX_VALUE, 200),
    ("limit_value", MAX_VALUE + 1, 422),
    ("empty_value", 0, 422),
];

/// A name of 41 characters is the longest (1 + 40), a value of 8192 bytes
/// the largest; one more is refused on both doors.
#[laravel::test]
async fn names_and_values_are_accepted_up_to_their_limits(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    for door in DOORS {
        for (name, length, status) in LIMITS {
            let input = secret(name, "V1", &"x".repeat(length));
            let answer = store(&app, &author, door, &input).await;
            assert_eq!(
                answer.status,
                status,
                "{door:?} name of {} chars, value of {length} bytes: {}",
                name.len(),
                answer.raw
            );
        }
    }
    let listed = index(&app, &author, Door::Rest).await;
    assert_eq!(
        names(&listed),
        [
            "a234567890123456789012345678901234567890",
            "a2345678901234567890123456789012345678901",
            "abc",
            "limit_value"
        ]
    );
}

/// A value is stored exactly as given on both doors: the input middleware
/// neither trims it nor turns it into null (found by review: a credential
/// with a trailing space was stored without it, unnoticed, since nobody
/// can read it back).
#[laravel::test]
async fn a_value_is_stored_exactly_as_given(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    for door in DOORS {
        let value = " pa ss\t\n";
        let answer = store(&app, &author, door, &secret("spaced", "V1", value)).await;
        assert_eq!(answer.status, 200, "{door:?}: {}", answer.raw);
        let plain = laravel::crypt::decrypt_string(&stored("spaced").await).expect("decrypt");
        assert_eq!(plain, value, "{door:?}");
        let blank = store(&app, &author, door, &secret("spaced", "V1", "   ")).await;
        assert_eq!(
            blank.status, 200,
            "{door:?}: a value of spaces is a value: {}",
            blank.raw
        );
    }
}

/// A value of the wrong type is refused without being quoted back.
#[laravel::test]
async fn a_value_that_is_no_text_is_not_quoted_back(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    for door in DOORS {
        let input = json!({ "name": "pin_code", "class": "V1", "secret_value": 987_654_321 });
        let answer = store(&app, &author, door, &input).await;
        assert_eq!(answer.status, 422, "{door:?}: {}", answer.raw);
        assert_hides(&answer, &["987654321"], "a number as value");
    }
}

/// A replace by another author names that author and a fresh time.
#[laravel::test]
async fn a_replace_names_who_changed_it_last(app: Application) {
    let org = org().await;
    let first = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[AUTHOR]).await;
    plant(&app, &first, "shared_key", "V1", "eins").await;
    let answer = store(&app, &second, Door::Mcp, &secret("shared_key", "V1", "zwei")).await;
    assert_eq!(answer.status, 200, "{}", answer.raw);
    let listed = index(&app, &first, Door::Rest).await;
    assert_eq!(listed.value[0]["updated_by"], json!(second.id), "{}", listed.raw);
}

/// Every command whose input carries a secret value is never offered to the
/// in-app agent, so no value is produced by or sent to a language model
/// (PIPE-16.3); an allow-list naming one is refused.
#[laravel::test]
async fn no_command_taking_a_secret_is_offered_to_the_agent(app: Application) {
    use app::bundles::ai_agent::{settings, tools};
    use ulb_bundle_ai_agent::settings::{DEFAULT_DAILY_TOKENS, Settings, SettingsInput};
    for entry in inventory::iter::<app::registry::NeverForAgent> {
        assert!(
            app::registry::command(entry.command).is_some(),
            "{} is no command",
            entry.command
        );
    }
    let fields = app::bundles::bi_platform::pipelines::secrets::VALUE_FIELDS;
    for command in app::registry::commands() {
        let schema = (command.input_schema)();
        let takes_secret = schema["properties"]
            .as_object()
            .is_some_and(|properties| properties.keys().any(|key| fields.contains(&key.as_str())));
        if takes_secret {
            assert!(
                app::registry::never_for_agent(command.name),
                "{} takes a secret",
                command.name
            );
        }
    }
    let org = org().await;
    let admin = person(&org, &[AUTHOR, "ai_agent.manage"]).await;
    let input = SettingsInput {
        name: "Robo".to_owned(),
        enabled: true,
        provider: "openai".to_owned(),
        model: "gpt-5".to_owned(),
        instructions: String::new(),
        allow_list: vec![STORE.to_owned()],
        daily_tokens: DEFAULT_DAILY_TOKENS,
    };
    let refused = settings::save(admin.id, &input).await.expect_err("refused");
    assert_eq!(refused.status().as_u16(), 422);
    let stale = Settings {
        name: input.name.clone(),
        enabled: true,
        provider: input.provider.clone(),
        model: input.model.clone(),
        instructions: String::new(),
        allow_list: vec![INDEX.to_owned(), STORE.to_owned()],
        daily_tokens: DEFAULT_DAILY_TOKENS,
    };
    settings::persist(admin.id, &stale).await.unwrap();
    let offered: Vec<&str> = tools::tools_for(&admin)
        .await
        .unwrap()
        .iter()
        .map(|tool| tool.name)
        .collect();
    assert_eq!(
        offered,
        vec![INDEX],
        "a stored allow-list naming a secret command offers only the rest"
    );
    let called = tools::call(admin.clone(), STORE, secret("from_model", "V1", "x"))
        .await
        .unwrap();
    assert_eq!(called, tools::Outcome::UnknownTool, "the agent cannot call it");
    let _ = app;
}

/// The name check of the command itself, behind the input schema (which
/// answers first on both doors): every rule holds on its own, so a name
/// breaking only one of them is refused (found by the mutation run: the
/// doors never reach this check with a bad name).
#[test]
fn the_name_check_holds_each_rule_on_its_own() {
    use app::bundles::bi_platform::pipelines::secrets::valid_name;
    for (name, valid) in [
        ("abc", true),
        ("a_1", true),
        ("a234567890123456789012345678901234567890", true),
        ("ab", false),
        ("a2345678901234567890123456789012345678901x", false),
        ("Abc", false),
        ("1abc", false),
        ("_abc", false),
        ("abC", false),
        ("ab-c", false),
        ("", false),
    ] {
        assert_eq!(valid_name(name), valid, "{name:?}");
    }
}
