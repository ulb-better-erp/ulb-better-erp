//! Bundle `bi-platform`, slice #421 second part (PIPE-03, PIPE-10): the
//! diff of two versions, restore as a new version, the key for Python
//! nodes, and import and export at the console. Hidden and missing
//! pipelines answer alike on every door.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::zone::data_access::READ_V2;

const VIEW: &str = app::bundles::bi_platform::pipelines::VIEW;
const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;
const PYTHON: &str = app::bundles::bi_platform::pipelines::PYTHON;
const DEPLOY: &str = app::bundles::bi_platform::deploy::DEPLOY;

const DIFF: &str = "bi_platform.pipelines.diff";
const RESTORE: &str = "bi_platform.pipelines.restore";
const IMPORT: &str = "bi_platform.pipelines.import";
const EXPORT: &str = "bi_platform.pipelines.export";
const VERSIONS: &str = "bi_platform.pipelines.versions";

const DEMO: &str = "bi/pipelines/opac_tickets.py";
const OPEN: &str = "component:default/open";

struct Org {
    root: OrgUnit,
    teams: [OrgUnit; 2],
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
    let first = unit(Some(&root), "team-a").await;
    let second = unit(Some(&root), "team-b").await;
    Org {
        root,
        teams: [first, second],
    }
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

/// A valid pipeline file with `key`, `title` and one source reading `services`.
fn file(key: &str, title: &str, services: &[&str]) -> String {
    let list = services
        .iter()
        .map(|service| format!("\"{service}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\"\"\"A test pipeline.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"{key}\", title=\"{title}\")\n\n\n\
         @source(api=\"/api/tickets\", services=[{list}])\ndef bronze_{key}(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_{key}(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_{key}}}\n        \"\"\"\n"
    )
}

/// The file of `file(key, ...)` with one more gold node in Python.
fn with_python(key: &str) -> String {
    file(key, "Python", &[OPEN]).replace("source, sql", "python, source, sql")
        + &format!(
            "\n\n@python(layer=\"gold\")\ndef gold_rows(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    \
             return list(bronze_{key})\n"
        )
}

fn demo() -> String {
    std::fs::read_to_string(DEMO).unwrap()
}

/// The demo with a new title, no schedule and a shorter doc of
/// `silver_tickets`; canonical as written.
fn demo_changed() -> String {
    demo()
        .replace(
            "title=\"OPAC tickets per day\", schedule=\"@daily\"",
            "title=\"OPAC-Tickets je Tag\"",
        )
        .replace(
            "\"\"\"One row per ticket with its day, state and channel.\"\"\"",
            "\"\"\"One row per ticket.\"\"\"",
        )
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// A read through both doors; they must answer alike, refusals included.
async fn read(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "{name}: REST and MCP alike");
    }
    rest
}

async fn import(app: &Application, user: &User, text: &str) -> (u16, Value) {
    doors::rest(app, user, command(IMPORT), &json!({ "file": text })).await
}

async fn restore(app: &Application, user: &User, key: &str, number: i64) -> (u16, Value) {
    doors::rest(app, user, command(RESTORE), &json!({ "key": key, "number": number })).await
}

/// The version numbers of `key`, newest first, as its author sees them.
async fn numbers(app: &Application, user: &User, key: &str) -> Vec<i64> {
    let (status, body) = read(app, user, VERSIONS, &json!({ "key": key })).await;
    assert_eq!(status, 200, "{body}");
    body["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| version["number"].as_i64().unwrap())
        .collect()
}

async fn exported(app: &Application, user: &User, key: &str, version: i64) -> Value {
    let (status, body) = read(app, user, EXPORT, &json!({ "key": key, "version": version })).await;
    assert_eq!(status, 200, "{body}");
    body
}

/// A file of its own under the temp directory, for the console.
fn temp_file(name: &str, text: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-pipeline-{name}-{}.py", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

fn changes_one_to_two() -> Value {
    json!([
        { "node": null, "what": "changed", "field": "title",
          "from": "OPAC tickets per day", "to": "OPAC-Tickets je Tag" },
        { "node": null, "what": "changed", "field": "schedule", "from": "@daily", "to": null },
        { "node": "silver_tickets", "what": "changed", "field": "doc",
          "from": "One row per ticket with its day, state and channel.", "to": "One row per ticket." },
    ])
}

/// Each change with `from` and `to` swapped, as the diff the other way.
fn reversed(changes: &Value) -> Value {
    let swapped = changes.as_array().unwrap().iter().map(|change| {
        let mut change = change.clone();
        let from = change["from"].take();
        change["from"] = change["to"].take();
        change["to"] = from;
        change
    });
    Value::Array(swapped.collect())
}

async fn diff(app: &Application, user: &User, input: &Value) -> (u16, Value) {
    read(app, user, DIFF, input).await
}

/// Two saved versions of the demo: the diff names each changed field,
/// header first; `to` defaults to the latest version.
async fn diff_of_two_versions(app: &Application, author: &User) {
    assert_eq!(import(app, author, &demo()).await.0, 201);
    let (status, body) = import(app, author, &demo_changed()).await;
    assert_eq!((status, body["version"].as_i64()), (201, Some(2)), "{body}");
    let (status, body) = diff(app, author, &json!({ "key": "opac_tickets", "from": 1 })).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({ "key": "opac_tickets", "from": 1, "to": 2, "changes": changes_one_to_two() })
    );
    let (_, back) = diff(app, author, &json!({ "key": "opac_tickets", "from": 2, "to": 1 })).await;
    assert_eq!(back["changes"], reversed(&changes_one_to_two()));
    let (_, same) = diff(app, author, &json!({ "key": "opac_tickets", "from": 2, "to": 2 })).await;
    assert_eq!(same["changes"], json!([]));
}

/// Restore on both doors: each saves the old file again as the next
/// version, alike apart from the number.
async fn restore_on_both_doors(app: &Application, author: &User) {
    let first = exported(app, author, "opac_tickets", 1).await;
    let second = exported(app, author, "opac_tickets", 2).await;
    let input = json!({ "key": "opac_tickets", "number": 1 });
    let (status, rest) = doors::rest(app, author, command(RESTORE), &input).await;
    assert_eq!(status, 201, "{rest}");
    let (status, mcp) = doors::tool(app, author, command(RESTORE), &input).await;
    assert_eq!(status, 201, "{mcp}");
    assert_eq!((rest["version"].as_i64(), mcp["version"].as_i64()), (Some(3), Some(4)));
    for answer in [&rest, &mcp] {
        assert_eq!(answer["key"], "opac_tickets");
        assert_eq!(answer["file"], first["file"], "the old file, unchanged");
        assert_eq!(answer["spec"], first["spec"]);
    }
    assert_eq!(numbers(app, author, "opac_tickets").await, [4, 3, 2, 1], "append-only");
    assert_eq!(
        exported(app, author, "opac_tickets", 1).await,
        first,
        "older versions stay"
    );
    assert_eq!(exported(app, author, "opac_tickets", 2).await, second);
    assert_eq!(exported(app, author, "opac_tickets", 3).await["file"], demo());
    let (_, same) = diff(app, author, &json!({ "key": "opac_tickets", "from": 1, "to": 3 })).await;
    assert_eq!(same["changes"], json!([]), "a restored version equals its original");
    let (_, back) = diff(app, author, &json!({ "key": "opac_tickets", "from": 2 })).await;
    assert_eq!(
        (back["to"].as_i64(), &back["changes"]),
        (Some(4), &reversed(&changes_one_to_two()))
    );
}

/// Every save is a new version with history, diff and restore.
#[laravel::test]
async fn every_save_is_a_version_with_history_diff_and_restore_req_pipe_10_1_2e73(app: Application) {
    let org = org().await;
    service("component:default/opac", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    diff_of_two_versions(&app, &author).await;
    restore_on_both_doors(&app, &author).await;
    for input in [
        json!({ "key": "opac_tickets", "from": 9 }),
        json!({ "key": "opac_tickets", "from": 1, "to": 9 }),
        json!({ "key": "missing", "from": 1 }),
    ] {
        assert_eq!(diff(&app, &author, &input).await.0, 404, "{input}");
    }
    assert_eq!(restore(&app, &author, "opac_tickets", 9).await.0, 404);
    assert_eq!(restore(&app, &author, "missing", 1).await.0, 404);
    assert_eq!(
        numbers(&app, &author, "opac_tickets").await,
        [4, 3, 2, 1],
        "a refusal saves nothing"
    );
}

/// The diff needs a key to see pipelines, like show: view, author or deploy.
#[laravel::test]
async fn the_diff_is_read_with_view_author_or_deploy(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    assert_eq!(import(&app, &author, &file("open", "Eins", &[OPEN])).await.0, 201);
    assert_eq!(import(&app, &author, &file("open", "Zwei", &[OPEN])).await.0, 201);
    let input = json!({ "key": "open", "from": 1, "to": 2 });
    for keys in [&[VIEW][..], &[DEPLOY], &[AUTHOR]] {
        let reader = person(&org, keys).await;
        let (status, body) = diff(&app, &reader, &input).await;
        assert_eq!(status, 200, "{keys:?}: {body}");
        assert_eq!(
            body["changes"],
            json!([{ "node": null, "what": "changed", "field": "title", "from": "Eins", "to": "Zwei" }])
        );
    }
    let nobody = person(&org, &[]).await;
    assert_eq!(diff(&app, &nobody, &input).await.0, 404);
}

/// Two pipelines, one only a V2 reader may see.
async fn open_and_closed(app: &Application, org: &Org) -> User {
    service(OPEN, "V1", &org.teams[0]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let author = person(org, &[AUTHOR, READ_V2]).await;
    assert_eq!(import(app, &author, &file("open", "Offen", &[OPEN])).await.0, 201);
    let closed = file("closed", "Geschlossen", &["component:default/team-b"]);
    assert_eq!(import(app, &author, &closed).await.0, 201);
    author
}

#[laravel::test]
async fn hidden_and_missing_pipelines_answer_alike_for_diff_and_restore(app: Application) {
    let org = org().await;
    let author = open_and_closed(&app, &org).await;
    let other = person(&org, &[AUTHOR, VIEW]).await;
    let hidden = diff(&app, &other, &json!({ "key": "closed", "from": 1 })).await;
    let missing = diff(&app, &other, &json!({ "key": "nothere", "from": 1 })).await;
    assert_eq!(hidden.0, 404, "{}", hidden.1);
    assert_eq!(hidden, missing, "diff: hidden as missing");
    assert_eq!(diff(&app, &author, &json!({ "key": "closed", "from": 1 })).await.0, 200);

    let hidden = restore(&app, &other, "closed", 1).await;
    let missing = restore(&app, &other, "nothere", 1).await;
    assert_eq!(hidden.0, 404, "{}", hidden.1);
    assert_eq!(hidden, missing, "restore: hidden as missing");
    let hidden = doors::tool(&app, &other, command(RESTORE), &json!({ "key": "closed", "number": 1 })).await;
    let missing = doors::tool(
        &app,
        &other,
        command(RESTORE),
        &json!({ "key": "nothere", "number": 1 }),
    )
    .await;
    assert_eq!((hidden.0, missing.0), (404, 404));
    assert_eq!(numbers(&app, &author, "closed").await, [1], "nothing saved");
}

/// Restore saves, so it needs the author key, checked before anything else:
/// a viewer learns nothing about which pipelines exist.
#[laravel::test]
async fn restore_needs_the_author_key_first(app: Application) {
    let org = org().await;
    let author = open_and_closed(&app, &org).await;
    let viewer = person(&org, &[VIEW, DEPLOY, READ_V2]).await;
    for (key, number) in [("open", 1), ("closed", 1), ("open", 9), ("nothere", 1)] {
        let (status, body) = restore(&app, &viewer, key, number).await;
        assert_eq!(status, 403, "{key} {number}: {body}");
        let (status, _) = doors::tool(
            &app,
            &viewer,
            command(RESTORE),
            &json!({ "key": key, "number": number }),
        )
        .await;
        assert_eq!(status, 403, "{key} {number} via MCP");
    }
    assert_eq!(numbers(&app, &author, "open").await, [1]);
    assert_eq!(numbers(&app, &author, "closed").await, [1]);
}

async fn first_three(app: &Application, author: &User) -> Vec<Value> {
    let mut files = Vec::new();
    for number in 1..=3 {
        files.push(exported(app, author, "kept", number).await);
    }
    files
}

/// Restore appends: the history keeps every version, the new one is the
/// latest plus one even when an older one is restored twice.
#[laravel::test]
async fn restore_appends_and_never_changes_older_versions(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    for title in ["Eins", "Zwei", "Drei"] {
        assert_eq!(import(&app, &author, &file("kept", title, &[OPEN])).await.0, 201);
    }
    let before = first_three(&app, &author).await;
    for (number, expected) in [(2, 4), (2, 5), (4, 6)] {
        let (status, body) = restore(&app, &author, "kept", number).await;
        assert_eq!((status, body["version"].as_i64()), (201, Some(expected)), "{body}");
        assert_eq!(body["file"], exported(&app, &author, "kept", number).await["file"]);
    }
    let after = first_three(&app, &author).await;
    assert_eq!(before, after, "older versions unchanged");
    assert_eq!(numbers(&app, &author, "kept").await, [6, 5, 4, 3, 2, 1]);
    let (_, latest) = read(&app, &author, "bi_platform.pipelines.show", &json!({ "key": "kept" })).await;
    assert_eq!(
        (latest["version"].as_i64(), latest["title"].as_str()),
        (Some(6), Some("Zwei"))
    );
}

/// A version with a Python node is saved only with the key `.python` on the
/// root besides `.author`, by import and by restore alike.
#[laravel::test]
async fn python_nodes_need_the_python_key_on_the_root(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let only_python = person(&org, &[PYTHON]).await;
    let on_a_team = person(&org, &[AUTHOR]).await;
    grant(&on_a_team, &org.teams[0], &[PYTHON]).await;
    for user in [&author, &only_python, &on_a_team] {
        let (status, body) = import(&app, user, &with_python("snake")).await;
        assert_eq!(status, 403, "{body}");
    }
    let (status, _) = read(&app, &author, "bi_platform.pipelines.show", &json!({ "key": "snake" })).await;
    assert_eq!(status, 404, "nothing saved");

    let python_author = person(&org, &[AUTHOR, PYTHON]).await;
    let (status, body) = import(&app, &python_author, &with_python("snake")).await;
    assert_eq!((status, body["version"].as_i64()), (201, Some(1)), "{body}");
    assert_eq!(
        import(&app, &author, &file("snake", "Ohne", &[OPEN])).await.0,
        201,
        "no Python node"
    );

    let (status, body) = restore(&app, &author, "snake", 1).await;
    assert_eq!(status, 403, "restoring a Python node: {body}");
    let (status, _) = doors::tool(&app, &author, command(RESTORE), &json!({ "key": "snake", "number": 1 })).await;
    assert_eq!(status, 403);
    assert_eq!(numbers(&app, &author, "snake").await, [2, 1], "nothing saved");
    assert_eq!(
        restore(&app, &author, "snake", 2).await.0,
        201,
        "a version without Python"
    );
    let (status, body) = restore(&app, &python_author, "snake", 1).await;
    assert_eq!((status, body["version"].as_i64()), (201, Some(4)), "{body}");
}

/// An old version is checked against today's rules again before it is
/// saved anew.
#[laravel::test]
async fn restore_checks_the_old_file_again(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    assert_eq!(import(&app, &author, &file("aged", "Alt", &[OPEN])).await.0, 201);
    let broken = file("aged", "Alt", &[OPEN]).replace("SELECT count(*)", "DELETE count(*)");
    let statement = format!(
        "INSERT INTO bi_pipeline_versions (pipeline_id, number, text, spec, sources, created_by, saved_at)
         SELECT pipeline_id, 2, $f${broken}$f$,
                CAST(replace(spec::text, 'SELECT count(*)', 'DELETE count(*)') AS jsonb),
                sources, created_by, saved_at
         FROM bi_pipeline_versions WHERE number = 1
           AND pipeline_id = (SELECT id FROM bi_pipelines WHERE key = 'aged')"
    );
    db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await)
        .await
        .unwrap();
    let (status, body) = restore(&app, &author, "aged", 2).await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(numbers(&app, &author, "aged").await, [2, 1], "nothing saved");
}

/// A file is imported on every door: REST, MCP and the console, with the
/// same rights and clearance checks.
#[laravel::test]
async fn a_file_is_imported_on_every_door_req_pipe_03_2_1d19(app: Application) {
    let org = org().await;
    service("component:default/opac", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    assert_eq!(import(&app, &author, &demo()).await.0, 201);
    let (status, body) = doors::tool(&app, &author, command(IMPORT), &json!({ "file": demo_changed() })).await;
    assert_eq!((status, body["version"].as_i64()), (201, Some(2)), "{body}");

    let path = temp_file("every-door", &demo());
    app.command_args(["bi:pipelines:import", &path, "--as", &author.email])
        .await
        .assert_successful()
        .assert_error_output_contains("version 3");
    assert_eq!(exported(&app, &author, "opac_tickets", 3).await["file"], demo());
    let output = app
        .command_args([
            "bi:pipelines:export",
            "opac_tickets",
            "--as",
            &author.email,
            "--version",
            "2",
        ])
        .await;
    output.assert_successful();
    let second = exported(&app, &author, "opac_tickets", 2).await;
    assert_eq!(output.output().trim_end(), second["file"].as_str().unwrap().trim_end());
    std::fs::remove_file(&path).unwrap();
    console_import_refusals(&app, &org).await;
    assert_eq!(
        numbers(&app, &author, "opac_tickets").await,
        [3, 2, 1],
        "no refusal saved"
    );
}

/// Each refusal at the console exits 1 with a message and saves nothing.
async fn console_import_refusals(app: &Application, org: &Org) {
    let viewer = person(org, &[VIEW]).await;
    let author = person(org, &[AUTHOR]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let demo_file = temp_file("refused-demo", &demo());
    let above = temp_file(
        "refused-above",
        &file("above", "Zu hoch", &["component:default/team-b"]),
    );
    let broken = temp_file("refused-broken", &demo().replace("SELECT day", "DELETE day"));
    let snake = temp_file("refused-python", &with_python("snake"));
    for (path, email, says) in [
        (&demo_file, "nobody@example.invalid", "no active account"),
        (&demo_file, viewer.email.as_str(), "bi_platform.pipelines.author"),
        (&above, author.email.as_str(), "clearance"),
        (&broken, author.email.as_str(), "line "),
        (&snake, author.email.as_str(), "bi_platform.pipelines.python"),
    ] {
        let result = app.command_args(["bi:pipelines:import", path, "--as", email]).await;
        result.assert_exit_code(1);
        let text = format!("{}{}", result.output(), result.error_output());
        assert!(text.contains(says), "{path} as {email}: {text}");
    }
    let missing = temp_file("refused-missing", "");
    std::fs::remove_file(&missing).unwrap();
    app.command_args(["bi:pipelines:import", &missing, "--as", &author.email])
        .await
        .assert_exit_code(1);
    for path in [demo_file, above, broken, snake] {
        std::fs::remove_file(path).unwrap();
    }
    let (status, _) = read(app, &author, "bi_platform.pipelines.show", &json!({ "key": "above" })).await;
    assert_eq!(status, 404, "nothing saved");
}

/// The console prints the canonical file of the latest or a given version.
#[laravel::test]
async fn the_console_exports_the_canonical_file(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let viewer = person(&org, &[VIEW]).await;
    let written = file("kept", "Eins", &[OPEN]).replace("title=\"Eins\"", "title='Eins'");
    assert_eq!(import(&app, &author, &written).await.0, 201);
    assert_eq!(import(&app, &author, &file("kept", "Zwei", &[OPEN])).await.0, 201);
    let canonical = exported(&app, &author, "kept", 1).await["file"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(
        canonical, written,
        "the console prints the canonical form, not the file as written"
    );
    let latest = exported(&app, &author, "kept", 2).await["file"]
        .as_str()
        .unwrap()
        .to_owned();
    for (version, expected) in [(Some("1"), canonical), (None, latest)] {
        let mut args = vec!["bi:pipelines:export", "kept", "--as", viewer.email.as_str()];
        args.extend(version.map(|version| ["--version", version]).into_iter().flatten());
        let result = app.command_args(args).await;
        result.assert_successful();
        assert_eq!(result.output().trim_end(), expected.trim_end(), "version {version:?}");
    }
    app.command_args(["bi:pipelines:export", "kept", "--as", &viewer.email, "--version", "9"])
        .await
        .assert_exit_code(1);
}

/// At the console a hidden pipeline exits like a missing one, with the same
/// message apart from the key asked for.
#[laravel::test]
async fn the_console_tells_hidden_from_missing_by_nothing(app: Application) {
    let org = org().await;
    let author = open_and_closed(&app, &org).await;
    let other = person(&org, &[AUTHOR, VIEW]).await;
    let run = async |key: &str, email: &str| {
        let result = app.command_args(["bi:pipelines:export", key, "--as", email]).await;
        result.assert_exit_code(1);
        let text = format!("{}\n{}", result.output(), result.error_output());
        assert!(text.contains("No such pipeline or version"), "{key}: {text}");
        assert!(!text.contains("Geschlossen") && !text.contains("SELECT"), "{text}");
        text.replace(key, "KEY")
    };
    let hidden = run("closed", &other.email).await;
    let missing = run("nothere", &other.email).await;
    assert_eq!(hidden, missing);
    let nobody = person(&org, &[]).await;
    assert_eq!(run("open", &nobody.email).await, run("nothere", &nobody.email).await);
    app.command_args(["bi:pipelines:export", "closed", "--as", &author.email])
        .await
        .assert_successful()
        .assert_output_contains("Geschlossen");
}

/// A disabled account acts at no door (I7): neither import nor export
/// runs `--as` it at the console.
#[laravel::test]
async fn the_console_refuses_a_disabled_account(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let viewer = person(&org, &[VIEW]).await;
    assert_eq!(import(&app, &author, &file("kept", "Eins", &[OPEN])).await.0, 201);
    let id = author.id;
    db::query!("UPDATE users SET disabled_at = now() WHERE id = {id}")
        .update()
        .await
        .unwrap();
    let path = temp_file("disabled", &file("kept", "Zwei", &[OPEN]));
    app.command_args(["bi:pipelines:import", &path, "--as", &author.email])
        .await
        .assert_exit_code(1);
    app.command_args(["bi:pipelines:export", "kept", "--as", &author.email])
        .await
        .assert_exit_code(1);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(numbers(&app, &viewer, "kept").await, vec![1]);
}
