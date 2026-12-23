//! Bundle `workflows` (#38, WF-01): versioned workflow definitions, the
//! binding of artifact types, and documents whose transitions the server
//! checks on both doors. The pure rules are tested in
//! `crates/bundles/workflows/src/*_tests.rs`; these tests check that the
//! doors apply them with the rights of the caller.

mod doors;

use std::future::Future;
use std::sync::Mutex;

use app::bundles::tickets::Ticket;
use app::bundles::workflows::{
    self as workflows, HookCall, HookFuture, MANAGE, PostHook, WorkflowDocument, WorkflowTransition,
};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::references::{ArtifactType, Lookup, ResolveFuture};
use app::registry::{self, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::InformationClass;

// Hooks of this test binary ------------------------------------------------

static CALLS: Mutex<Vec<HookCall>> = Mutex::new(Vec::new());

fn record(call: HookCall) -> HookFuture {
    Box::pin(async move {
        CALLS.lock().map_err(|_| laravel::abort(500))?.push(call);
        Ok(())
    })
}

fn fail(_call: HookCall) -> HookFuture {
    Box::pin(async { Err(laravel::abort_with(500, "hook failed on purpose")) })
}

inventory::submit! {
    PostHook { key: "test.record", bundle: "files", description: "Records the call (test).", run: record }
}
inventory::submit! {
    PostHook { key: "test.fail", bundle: "workflows", description: "Fails (test).", run: fail }
}

fn calls_for(artifact: &str) -> Vec<HookCall> {
    CALLS
        .lock()
        .map(|calls| calls.iter().filter(|call| call.artifact == artifact).cloned().collect())
        .unwrap_or_default()
}

// Fixture --------------------------------------------------------------------

/// A team with its space and a ticket in it; a lead (role "Leitung", holds
/// `files.upload` on the team), a plain member, a member of the
/// department above (sees the space, not the team's persons), a stranger
/// of an isolated institute, and an administrator with [`MANAGE`].
struct Org {
    admin: User,
    lead: User,
    member: User,
    above: User,
    stranger: User,
    space: Space,
    ticket: String,
}

async fn kind(key: &str, isolated: bool, owns_services: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: owns_services
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

async fn ticket(space: &Space, subject: &str) -> laravel::Result<String> {
    let ticket = create!(Ticket {
        space_id: space.id,
        requester_id: None,
        requester_email: Some("leser@example.org".to_owned()),
        subject: subject,
        channel: "mail",
        status: "new"
    })
    .await?;
    Ok(format!("TK-{}", ticket.id))
}

async fn org() -> laravel::Result<Org> {
    let top = kind("directorate", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let root = unit(None, &top, "Organisation").await?;
    let department = unit(Some(&root), &kind("department", false, false).await?, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let institute = unit(Some(&root), &kind("institute", true, false).await?, "Institute").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institute team").await?;
    let admin = join(&root).await?;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, admin.id, root.id).await?;
    let lead = join(&team).await?;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id).await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await?;
    Ok(Org {
        ticket: ticket(&space, "Bitte prüfen").await?,
        member: join(&team).await?,
        above: join(&department).await?,
        stranger: join(&institute_team).await?,
        admin,
        lead,
        space,
    })
}

/// Draft, review, published; submit assigns the actor; publish needs `files.upload` on the team; reject needs the
/// assignee and a comment; reopen from every state.
fn review() -> Value {
    json!({
        "states": [
            { "key": "draft", "label": "Entwurf", "category": "todo" },
            { "key": "review", "label": "In Prüfung", "category": "in_progress" },
            { "key": "published", "label": "Veröffentlicht", "category": "done" }
        ],
        "initial": "draft",
        "transitions": [
            { "key": "submit", "label": "Zur Prüfung", "from": ["draft"], "to": "review",
              "post_functions": [{ "type": "assign_to_actor" }] },
            { "key": "publish", "label": "Veröffentlichen", "from": ["review"], "to": "published",
              "conditions": [{ "type": "permission", "key": "files.upload" }],
              "post_functions": [{ "type": "set_resolution", "value": "Erledigt" }] },
            { "key": "reject", "label": "Zurückweisen", "from": ["review"], "to": "draft",
              "conditions": [{ "type": "assignee" }], "validators": [{ "type": "comment" }],
              "post_functions": [{ "type": "unassign" }] },
            { "key": "reopen", "label": "Wieder öffnen", "to": "draft",
              "post_functions": [{ "type": "clear_resolution" }] }
        ]
    })
}

async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    doors::rest(app, user, command, input).await
}

async fn create_bound(app: &Application, org: &Org, definition: &Value) -> u64 {
    let input = json!({ "key": "review", "name": "Prüfung", "definition": definition });
    let (status, created) = call(app, &org.admin, "workflows.store", &input).await;
    assert_eq!(status, 201, "{created}");
    let id = created["id"].as_u64().unwrap_or_default();
    let binding = json!({ "artifact_type": "TK", "workflow_id": id });
    assert_eq!(
        call(app, &org.admin, "workflows.bindings.update", &binding).await.0,
        200
    );
    id
}

async fn run(app: &Application, user: &User, artifact: &str, key: &str, comment: Option<&str>) -> (u16, Value) {
    let mut input = json!({ "artifact": artifact, "transition": key });
    if let Some(comment) = comment {
        input["comment"] = json!(comment);
    }
    call(app, user, "workflows.documents.transition", &input).await
}

fn keys(body: &Value) -> Vec<String> {
    body["transitions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["key"].as_str().map(str::to_owned))
        .collect()
}

// Definitions and versions ------------------------------------------------------

#[laravel::test]
async fn a_manager_creates_a_workflow_and_a_change_is_a_new_version(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = create_bound(&app, &org, &review()).await;
    let mut changed = review();
    changed["states"][2]["label"] = json!("Freigegeben");
    let input = json!({ "workflow_id": id, "definition": changed });
    let (status, body) = call(&app, &org.admin, "workflows.versions.store", &input).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["version"], 2);
    assert_eq!(body["versions"].as_array().map(Vec::len), Some(2));
    // The old version is unchanged and still readable.
    let (_, first) = call(
        &app,
        &org.member,
        "workflows.show",
        &json!({ "workflow_id": id, "version": 1 }),
    )
    .await;
    assert_eq!(first["definition"]["states"][2]["label"], "Veröffentlicht");
    assert_eq!(first["latest"], 2);
    // The same definition again is no new version.
    assert_eq!(call(&app, &org.admin, "workflows.versions.store", &input).await.0, 409);
    let (status, _) = call(
        &app,
        &org.member,
        "workflows.show",
        &json!({ "workflow_id": id, "version": 3 }),
    )
    .await;
    assert_eq!(status, 404);
    let (_, listed) = call(&app, &org.member, "workflows.index", &json!({})).await;
    let mine = listed["workflows"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|w| w["id"] == id)
        .cloned();
    let mine = mine.unwrap_or_default();
    assert_eq!(mine["version"], 2);
    assert_eq!(mine["bound_to"], json!(["TK"]));
    assert_eq!(mine["states"], 3);
    Ok(())
}

#[laravel::test]
async fn only_managers_change_workflows_and_bindings(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let store = json!({ "key": "review", "name": "Prüfung", "definition": review() });
    for user in [&org.lead, &org.member] {
        assert_eq!(call(&app, user, "workflows.store", &store).await.0, 403);
    }
    let id = create_bound(&app, &org, &review()).await;
    assert_eq!(
        call(&app, &org.admin, "workflows.store", &store).await.0,
        409,
        "key in use"
    );
    let version = json!({ "workflow_id": id, "definition": review() });
    assert_eq!(call(&app, &org.lead, "workflows.versions.store", &version).await.0, 403);
    let unbind = json!({ "artifact_type": "TK", "workflow_id": null });
    assert_eq!(call(&app, &org.lead, "workflows.bindings.update", &unbind).await.0, 403);
    let unknown = json!({ "artifact_type": "XX", "workflow_id": id });
    assert_eq!(
        call(&app, &org.admin, "workflows.bindings.update", &unknown).await.0,
        422
    );
    let missing = json!({ "artifact_type": "TK", "workflow_id": id + 99 });
    assert_eq!(
        call(&app, &org.admin, "workflows.bindings.update", &missing).await.0,
        422
    );
    let (status, bindings) = call(&app, &org.admin, "workflows.bindings.update", &unbind).await;
    assert_eq!(status, 200);
    let tk = bindings
        .as_array()
        .into_iter()
        .flatten()
        .find(|b| b["artifact_type"] == "TK");
    assert_eq!(tk.map(|b| b["workflow_id"].clone()), Some(Value::Null));
    assert_eq!(
        call(&app, &org.member, "workflows.show", &json!({ "workflow_id": id + 99 }))
            .await
            .0,
        404
    );
    Ok(())
}

/// A second database session, outside the application's pool (as in
/// `tests/events.rs`).
async fn second_session() -> laravel::db::sqlx::PgConnection {
    use laravel::db::sqlx::Connection as _;
    use laravel::db::sqlx::postgres::{PgConnectOptions, PgConnection};

    let database: String = laravel::db::query!("SELECT current_database()")
        .scalar()
        .await
        .expect("database")
        .expect("a name");
    let config = laravel::config();
    let source = &config.database.connections[&config.database.default].source;
    let laravel::config::database::Source::Url(url) = source else {
        panic!("the test database is configured by URL");
    };
    let options: PgConnectOptions = url.parse().expect("a PostgreSQL URL");
    PgConnection::connect_with(&options.database(&database))
        .await
        .expect("a second session")
}

/// An artifact type only the race test binds: its committed rows outlive
/// the test's transaction, so they must not meet another test's.
const RACE_TYPE: &str = "WFRACE";

fn no_badges(_lookup: Lookup) -> ResolveFuture {
    Box::pin(async { Ok(Vec::new()) })
}

inventory::submit! {
    ArtifactType { prefix: RACE_TYPE, bundle: "workflows", label: "Testtyp", class: InformationClass::V1, resolve: no_badges }
}

/// Runs `held` in a second session's open transaction, starts `action`,
/// checks that it waits for that transaction, commits it, and returns what
/// `action` answered. So a write that races another manager's write meets
/// a committed duplicate every time (#38: three check-then-insert writes
/// answered `500`). `setup` runs committed before; both get `marker`, a
/// text unique to this run, as `$1`. The committed rows outlive the test's
/// transaction: they use keys only this run makes.
async fn raced<T: Send + 'static>(
    setup: &str,
    held: &str,
    marker: &str,
    action: impl Future<Output = laravel::Result<T>> + Send + 'static,
) -> laravel::Result<T> {
    let mut other = second_session().await;
    for (sql, open) in [(setup, false), (held, true)] {
        if open {
            laravel::db::sqlx::query("BEGIN")
                .execute(&mut other)
                .await
                .expect("begin");
        }
        if !sql.is_empty() {
            laravel::db::sqlx::query(laravel::db::sqlx::AssertSqlSafe(sql.to_owned()))
                .bind(marker.to_owned())
                .execute(&mut other)
                .await
                .expect("the other session's write");
        }
    }
    let waiting = laravel::task::spawn(action);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "the write waits for the other one");
    laravel::db::sqlx::query("COMMIT")
        .execute(&mut other)
        .await
        .expect("commit");
    let answer = tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
        .await
        .expect("the write goes on once the other is committed")
        .expect("task");
    remove_committed(other, marker).await;
    answer
}

/// What [`raced`]'s other session committed for `$1`: the account, its
/// workflow with every version and binding. One statement, so the foreign
/// keys are checked once at its end.
const REMOVE_COMMITTED: &str = "WITH workflow AS (SELECT id FROM workflows WHERE key = replace($1, '-', '_')),
    bindings AS (DELETE FROM workflow_bindings WHERE workflow_id IN (SELECT id FROM workflow)),
    versions AS (DELETE FROM workflow_versions WHERE workflow_id IN (SELECT id FROM workflow)),
    workflows AS (DELETE FROM workflows WHERE id IN (SELECT id FROM workflow))
    DELETE FROM users WHERE email = $1 || '@example.test'";

/// Deletes the rows `other` committed for `marker`. Left behind, they reached
/// the next test of any program that borrowed the same database copy (a
/// second `users` row in tests/user_create.rs once the test programs ran
/// side by side, #667). The test's own transaction may still hold one of
/// them (the binding it replaced): the delete then waits on the server for
/// the rollback that ends the test, and the server finishes it even if this
/// process has ended. So this returns once the delete is done or waits for
/// a lock.
async fn remove_committed(mut other: laravel::db::sqlx::PgConnection, marker: &str) {
    use laravel::db::sqlx::Connection as _;

    let pid: i32 = laravel::db::sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut other)
        .await
        .expect("the other session's process");
    let marker = marker.to_owned();
    let delete = laravel::task::spawn(async move {
        laravel::db::sqlx::query(REMOVE_COMMITTED)
            .bind(marker)
            .execute(&mut other)
            .await
            .expect("the committed rows are deleted");
        other.close().await.expect("close");
    });
    let mut watcher = second_session().await;
    for _ in 0..1000 {
        if delete.is_finished() {
            break;
        }
        let waits: bool = laravel::db::sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid = $1 AND wait_event_type = 'Lock')",
        )
        .bind(pid)
        .fetch_one(&mut watcher)
        .await
        .expect("the other session's state");
        if waits {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    watcher.close().await.expect("close");
    if delete.is_finished() {
        delete.await.expect("task");
    }
}

/// An account and a workflow `$1` (with `_` for `-`) whose version 1 is
/// [`review`], committed by the other session; a valid definition, because
/// the other tests of this file list every workflow.
fn other_workflow() -> String {
    let definition = review().to_string().replace('\'', "''");
    OTHER_WORKFLOW.replace("'{}'::jsonb", &format!("'{definition}'::jsonb"))
}

const OTHER_WORKFLOW: &str = "WITH account AS (
        INSERT INTO users (name, email, password, created_at, updated_at)
        VALUES ('Race', $1 || '@example.test', 'x', now(), now()) RETURNING id),
    workflow AS (
        INSERT INTO workflows (key, name, created_by, created_at, updated_at)
        SELECT replace($1, '-', '_'), 'Race', id, now(), now() FROM account RETURNING id, created_by)
    INSERT INTO workflow_versions (workflow_id, version, definition, created_by, created_at, updated_at)
    SELECT id, 1, '{}'::jsonb, created_by, now(), now() FROM workflow";

fn marker(id: u64) -> String {
    format!(
        "race-{}-{id}-{}",
        std::process::id(),
        laravel::now().timestamp().as_millisecond()
    )
}

/// Two managers bind the same type at once: the second waits for the
/// first and then replaces its binding (found in the browser tests).
#[laravel::test]
async fn a_binding_made_at_the_same_moment_is_replaced_not_refused(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let input = json!({ "key": "race_mine", "name": "Prüfung", "definition": review() });
    let (status, created) = call(&app, &org.admin, "workflows.store", &input).await;
    assert_eq!(status, 201, "{created}");
    let id = created["id"].as_u64().unwrap_or_default();
    let admin = org.admin.id;
    let held = format!(
        "INSERT INTO workflow_bindings (artifact_type, workflow_id, created_at, updated_at)
         SELECT '{RACE_TYPE}', id, now(), now() FROM workflows WHERE key = replace($1, '-', '_')"
    );
    // A binding an earlier run committed would refuse the held insert at once.
    let mut cleanup = second_session().await;
    laravel::db::sqlx::query(laravel::db::sqlx::AssertSqlSafe(format!(
        "DELETE FROM workflow_bindings WHERE artifact_type = '{RACE_TYPE}'"
    )))
    .execute(&mut cleanup)
    .await
    .expect("cleanup");
    let mark = marker(id);
    let answer = raced(&other_workflow(), &held, &mark, async move {
        workflows::bind(admin, RACE_TYPE, Some(id)).await.map(|_| ())
    })
    .await;
    assert!(answer.is_ok(), "{answer:?}");
    let rows = app::bundles::workflows::WorkflowBinding::query()
        .filter(app::bundles::workflows::WorkflowBinding::artifact_type.eq(RACE_TYPE))
        .get()
        .await?;
    assert_eq!(rows.iter().map(|row| row.workflow_id).collect::<Vec<_>>(), [id]);
    Ok(())
}

/// Two managers create the same key at once: the second gets `409`.
#[laravel::test]
async fn a_workflow_created_at_the_same_moment_is_a_conflict(_app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let admin = org.admin.id;
    let mark = marker(admin);
    let key = mark.replace('-', "_");
    let answer = raced("", &other_workflow(), &mark, async move {
        workflows::create(admin, &key, "Race", &review()).await.map(|_| ())
    })
    .await;
    assert_eq!(answer.map_err(|error| error.status().as_u16()), Err(409));
    Ok(())
}

/// Two managers store the next version at once: the second gets `409`.
#[laravel::test]
async fn a_version_stored_at_the_same_moment_is_a_conflict(_app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let admin = org.admin.id;
    let mark = marker(admin);
    let held = format!(
        "INSERT INTO workflow_versions (workflow_id, version, definition, created_by, created_at, updated_at)
         SELECT id, 2, '{}'::jsonb, created_by, now(), now() FROM workflows WHERE key = replace($1, '-', '_')",
        review().to_string().replace('\'', "''")
    );
    let key = mark.replace('-', "_");
    let mut changed = review();
    changed["states"][0]["label"] = json!("Neu");
    let answer = raced(&other_workflow(), &held, &mark, async move {
        let workflow = workflows::Workflow::first_where(workflows::Workflow::key.eq(key.as_str()))
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        workflows::add_version(admin, workflow.id, &changed).await.map(|_| ())
    })
    .await;
    assert_eq!(answer.map_err(|error| error.status().as_u16()), Err(409));
    Ok(())
}

#[laravel::test]
async fn a_bad_definition_is_refused_with_every_problem_on_both_doors(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let mut bad = review();
    bad["initial"] = json!("nowhere");
    bad["transitions"][1]["conditions"][0]["key"] = json!("no.such.key");
    bad["transitions"][0]["post_functions"] = json!([{ "type": "hook", "key": "no.hook" }]);
    let input = json!({ "key": "bad", "name": "Kaputt", "definition": bad });
    let command = registry::command("workflows.store").or_abort(500)?;
    for (status, body) in [
        doors::rest(&app, &org.admin, command, &input).await,
        doors::tool(&app, &org.admin, command, &input).await,
    ] {
        assert_eq!(status, 422, "{body}");
        let text = body.to_string();
        for part in [
            "initial state `nowhere`",
            "unknown permission `no.such.key`",
            "unknown post-function `no.hook`",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
    }
    for (key, name) in [("Bad", "Name"), ("bad", " ")] {
        let input = json!({ "key": key, "name": name, "definition": review() });
        assert_eq!(
            call(&app, &org.admin, "workflows.store", &input).await.0,
            422,
            "{key} {name}"
        );
    }
    assert!(workflows::index().await?.iter().all(|workflow| workflow.key != "bad"));
    Ok(())
}

/// A workflow's name is trimmed and holds 1 to `MAX_LABEL_CHARS`
/// characters (not bytes) on both doors: REST trims blank input away
/// before the command sees it, MCP hands it over as sent.
#[laravel::test]
async fn names_are_trimmed_and_bounded_on_both_doors(app: Application) -> laravel::Result<()> {
    use ulb_bundle_workflows::MAX_LABEL_CHARS;
    let org = org().await?;
    let command = registry::command("workflows.store").or_abort(500)?;
    let longest = "ä".repeat(MAX_LABEL_CHARS);
    let cases = [
        ("  Prüfung  ", Some("Prüfung")),
        (longest.as_str(), Some(longest.as_str())),
        (" ", None),
        ("", None),
        (&*format!("{longest}ä"), None),
    ];
    let mut created = 0;
    for door in ["rest", "mcp"] {
        for (name, stored) in cases {
            created += 1;
            let key = format!("name_{created}");
            let input = json!({ "key": key, "name": name, "definition": review() });
            let (status, body) = if door == "rest" {
                doors::rest(&app, &org.admin, command, &input).await
            } else {
                doors::tool(&app, &org.admin, command, &input).await
            };
            match stored {
                Some(stored) => {
                    assert_eq!(status, 201, "{door} `{name}`: {body}");
                    assert_eq!(body["name"], stored, "{door} `{name}`");
                }
                None => assert_eq!(status, 422, "{door} `{name}`: {body}"),
            }
        }
    }
    // Only this test's keys: the race tests commit from a second session.
    let names: Vec<String> = workflows::index()
        .await?
        .into_iter()
        .filter(|w| w.key.starts_with("name_"))
        .map(|w| w.name)
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(
        names.iter().all(|name| name == "Prüfung" || *name == longest),
        "{names:?}"
    );
    Ok(())
}

/// The bindings list every artifact type once, each with its own
/// workflow: binding one type leaves every other type unbound.
#[laravel::test]
async fn a_binding_names_only_its_own_type(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = create_bound(&app, &org, &review()).await;
    let listed = workflows::bindings().await?;
    let types = app::references::types();
    assert!(types.len() > 1, "a second type shows the binding stays on its own");
    let expected: Vec<(&str, Option<u64>)> = types
        .iter()
        .map(|kind| (kind.prefix, (kind.prefix == "TK").then_some(id)))
        .collect();
    let actual: Vec<(&str, Option<u64>)> = listed
        .iter()
        .map(|binding| (binding.artifact_type.as_str(), binding.workflow_id))
        .collect();
    assert_eq!(actual, expected);
    Ok(())
}

// Documents and transitions -----------------------------------------------------

#[laravel::test]
async fn transitions_are_checked_on_the_server_for_every_actor(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    create_bound(&app, &org, &review()).await;
    let show = json!({ "artifact": org.ticket });
    let (status, fresh) = call(&app, &org.member, "workflows.documents.show", &show).await;
    assert_eq!(status, 200, "{fresh}");
    assert_eq!(fresh["state"]["key"], "draft");
    assert_eq!(keys(&fresh), ["submit", "reopen"]);
    assert_eq!(fresh["artifact"]["id"], org.ticket.as_str());
    // Nothing is stored before the first transition.
    assert_eq!(WorkflowDocument::query().count().await?, 0);

    // Not from this state, unknown, hidden.
    assert_eq!(run(&app, &org.member, &org.ticket, "publish", None).await.0, 422);
    assert_eq!(run(&app, &org.member, &org.ticket, "fly", None).await.0, 422);
    assert_eq!(run(&app, &org.stranger, &org.ticket, "submit", None).await.0, 404);

    let (status, submitted) = run(&app, &org.member, &org.ticket, "submit", Some("  bitte  ")).await;
    assert_eq!(status, 200, "{submitted}");
    assert_eq!(submitted["state"]["key"], "review");
    assert_eq!(submitted["assignee"]["id"], org.member.id);
    assert_eq!(submitted["history"][0]["comment"], "bitte");
    assert_eq!(keys(&submitted), ["reject", "reopen"], "the member lacks files.upload");

    // A condition that does not hold is 403; the lead holds files.upload.
    assert_eq!(run(&app, &org.member, &org.ticket, "publish", None).await.0, 403);
    let (_, for_lead) = call(&app, &org.lead, "workflows.documents.show", &show).await;
    assert_eq!(keys(&for_lead), ["publish", "reopen"], "the lead is not the assignee");
    assert_eq!(run(&app, &org.lead, &org.ticket, "reject", Some("nein")).await.0, 403);
    // A validator refuses a blank comment.
    assert_eq!(run(&app, &org.member, &org.ticket, "reject", Some(" ")).await.0, 422);
    let (_, published) = run(&app, &org.lead, &org.ticket, "publish", None).await;
    assert_eq!(published["state"]["key"], "published");
    assert_eq!(published["resolution"], "Erledigt");
    assert_eq!(published["history"].as_array().map(Vec::len), Some(2));
    assert_eq!(published["history"][0]["from"], "review");
    let (_, reopened) = run(&app, &org.member, &org.ticket, "reopen", None).await;
    assert_eq!(reopened["resolution"], Value::Null);
    assert_eq!(WorkflowTransition::query().count().await?, 3);
    assert_eq!(
        call(&app, &org.stranger, "workflows.documents.show", &show).await.0,
        404
    );
    Ok(())
}

/// Every transition of the fixture, run by every kind of actor from every
/// state it can be in: the server runs exactly the transitions the
/// document view offers that actor. A condition the view and the server
/// judge differently fails here.
#[laravel::test]
async fn the_server_runs_exactly_what_the_view_offers(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    create_bound(&app, &org, &review()).await;
    let transitions = ["submit", "publish", "reject", "reopen"];
    // Paths that bring a fresh ticket to each state, run by the lead.
    let paths: [&[&str]; 3] = [&[], &["submit"], &["submit", "publish"]];
    for (index, path) in paths.iter().enumerate() {
        for actor in [&org.lead, &org.member] {
            for transition in transitions {
                let artifact = ticket(&org.space, &format!("t{index}-{}-{transition}", actor.id)).await?;
                for step in *path {
                    assert_eq!(run(&app, &org.lead, &artifact, step, Some("x")).await.0, 200, "{step}");
                }
                let (_, view) = call(
                    &app,
                    actor,
                    "workflows.documents.show",
                    &json!({ "artifact": artifact }),
                )
                .await;
                let offered = keys(&view).contains(&transition.to_owned());
                let (status, body) = run(&app, actor, &artifact, transition, Some("x")).await;
                assert_eq!(
                    offered,
                    status == 200,
                    "{transition} after {path:?} by {}: {status} {body}",
                    actor.id
                );
            }
        }
    }
    Ok(())
}

#[laravel::test]
async fn a_document_stays_on_the_version_it_started_on(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = create_bound(&app, &org, &review()).await;
    run(&app, &org.member, &org.ticket, "submit", None).await;
    let mut changed = review();
    changed["states"][0]["label"] = json!("Neu");
    let input = json!({ "workflow_id": id, "definition": changed });
    assert_eq!(call(&app, &org.admin, "workflows.versions.store", &input).await.0, 201);
    let (_, old) = call(
        &app,
        &org.member,
        "workflows.documents.show",
        &json!({ "artifact": org.ticket }),
    )
    .await;
    assert_eq!(old["workflow"]["version"], 1);
    assert_eq!(old["states"][0]["label"], "Entwurf");
    let other = ticket(&org.space, "neu").await?;
    let (_, new) = call(
        &app,
        &org.member,
        "workflows.documents.show",
        &json!({ "artifact": other }),
    )
    .await;
    assert_eq!(new["workflow"]["version"], 2);
    assert_eq!(new["state"]["label"], "Neu");
    // Unbinding stops new documents, not running ones.
    let unbind = json!({ "artifact_type": "TK", "workflow_id": null });
    call(&app, &org.admin, "workflows.bindings.update", &unbind).await;
    assert_eq!(
        call(
            &app,
            &org.member,
            "workflows.documents.show",
            &json!({ "artifact": other })
        )
        .await
        .0,
        404
    );
    let (status, _) = run(&app, &org.member, &org.ticket, "reopen", None).await;
    assert_eq!(status, 200);
    Ok(())
}

#[laravel::test]
async fn hooks_run_in_the_transaction_and_only_while_their_bundle_is_on_req_grd_07_2_b20f(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    // Only this test records calls: the static is shared by the tests that
    // run in parallel, each with its own database and ids.
    let mut definition = review();
    definition["transitions"][0]["post_functions"] =
        json!([{ "type": "assign_to_actor" }, { "type": "hook", "key": "test.record" }]);
    definition["transitions"][3]["post_functions"] = json!([{ "type": "hook", "key": "test.fail" }]);
    create_bound(&app, &org, &definition).await;
    run(&app, &org.member, &org.ticket, "submit", None).await;
    let calls = calls_for(&org.ticket);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0],
        HookCall {
            artifact: org.ticket.clone(),
            transition: "submit".into(),
            from: "draft".into(),
            to: "review".into(),
            actor_id: org.member.id,
        }
    );
    // A failing hook rolls the whole transition back.
    let (status, body) = run(&app, &org.member, &org.ticket, "reopen", None).await;
    assert_eq!(status, 500, "{body}");
    let (_, still) = call(
        &app,
        &org.member,
        "workflows.documents.show",
        &json!({ "artifact": org.ticket }),
    )
    .await;
    assert_eq!(still["state"]["key"], "review");
    assert_eq!(WorkflowTransition::query().count().await?, 1);
    // The hook of a bundle switched off for the space is skipped.
    set_switch("files", org.space.id, false).await?;
    let other = ticket(&org.space, "ohne Dateien").await?;
    assert_eq!(run(&app, &org.member, &other, "submit", None).await.0, 200);
    assert_eq!(calls_for(&other), []);
    Ok(())
}

#[laravel::test]
async fn assignees_and_actors_are_named_only_to_who_sees_them(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    create_bound(&app, &org, &review()).await;
    run(&app, &org.lead, &org.ticket, "submit", None).await;
    let command = registry::command("workflows.documents.show").or_abort(500)?;
    let input = json!({ "artifact": org.ticket });
    for (viewer, named) in [(&org.lead, true), (&org.member, true), (&org.above, false)] {
        for (status, body) in [
            doors::rest(&app, viewer, command, &input).await,
            doors::tool(&app, viewer, command, &input).await,
        ] {
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["assigned"], true);
            let expected = if named { json!(org.lead.id) } else { Value::Null };
            assert_eq!(body["assignee"]["id"], expected, "assignee");
            assert_eq!(body["history"][0]["actor"]["id"], expected, "actor");
        }
    }
    Ok(())
}

#[laravel::test]
async fn mcp_answers_like_rest(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = create_bound(&app, &org, &review()).await;
    for (name, input) in [
        ("workflows.index", json!({})),
        ("workflows.show", json!({ "workflow_id": id })),
        ("workflows.documents.show", json!({ "artifact": org.ticket })),
    ] {
        let command = registry::command(name).or_abort(500)?;
        let rest = doors::rest(&app, &org.member, command, &input).await;
        assert_eq!(rest, doors::tool(&app, &org.member, command, &input).await, "{name}");
        assert_eq!(rest.0, 200, "{name}");
    }
    let command = registry::command("workflows.documents.transition").or_abort(500)?;
    let input = json!({ "artifact": org.ticket, "transition": "submit" });
    let (status, body) = doors::tool(&app, &org.member, command, &input).await;
    assert_eq!((status, &body["state"]["key"]), (200, &json!("review")));
    assert_eq!(
        doors::tool(&app, &org.member, command, &input).await.0,
        422,
        "not from review"
    );
    for artifact in ["TK-0", "nonsense", "ORG-x"] {
        let input = json!({ "artifact": artifact });
        let command = registry::command("workflows.documents.show").or_abort(500)?;
        assert_eq!(
            doors::rest(&app, &org.member, command, &input).await.0,
            404,
            "{artifact}"
        );
    }
    Ok(())
}

#[laravel::test]
async fn the_switch_of_a_space_stops_its_documents(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    create_bound(&app, &org, &review()).await;
    set_switch("workflows", org.space.id, false).await?;
    let show = json!({ "artifact": org.ticket });
    assert_eq!(call(&app, &org.member, "workflows.documents.show", &show).await.0, 403);
    assert_eq!(run(&app, &org.member, &org.ticket, "submit", None).await.0, 403);
    // A stranger learns nothing from the switch.
    assert_eq!(
        call(&app, &org.stranger, "workflows.documents.show", &show).await.0,
        404
    );
    app.get(format!("/workflows/documents/{}", org.ticket))
        .acting_as(&org.member)
        .await
        .assert_not_found();
    // Workflows themselves belong to no space.
    assert_eq!(call(&app, &org.member, "workflows.index", &json!({})).await.0, 200);
    Ok(())
}

#[laravel::test]
async fn the_pages_show_workflows_the_editor_and_a_document(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = create_bound(&app, &org, &review()).await;
    app.get("/workflows")
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("workflows/Index")
        .equals("can_manage", false);
    app.get("/workflows")
        .acting_as(&org.admin)
        .await
        .assert_inertia()
        .equals("can_manage", true);
    app.get(format!("/workflows/{id}?version=1"))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("workflows/Show")
        .equals("workflow.definition.initial", "draft")
        .equals("vocabulary.max_label", 80);
    app.get(format!("/workflows/documents/{}", org.ticket))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("workflows/Document")
        .equals("document.state.key", "draft")
        .equals("max_comment", 2000);
    app.get(format!("/workflows/documents/{}", org.ticket))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    app.get(format!("/workflows/{}", id + 99))
        .acting_as(&org.member)
        .await
        .assert_not_found();
    Ok(())
}

/// The editor lists the documents on the workflow, so each document's page
/// with its approvals is a click away (found by `tests/navigation.rs`), and
/// only those the viewer sees: the stranger of the institute gets none.
#[laravel::test]
async fn the_editor_links_the_documents_the_viewer_sees(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let id = create_bound(&app, &org, &review()).await;
    app.get(format!("/workflows/{id}"))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("documents", json!([]));
    assert_eq!(run(&app, &org.member, &org.ticket, "submit", None).await.0, 200);
    app.get(format!("/workflows/{id}"))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("documents", json!([{ "artifact": org.ticket, "state": "review" }]));
    app.get(format!("/workflows/{id}"))
        .acting_as(&org.stranger)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("documents", json!([]));
    Ok(())
}

#[test]
fn every_registered_hook_has_a_unique_valid_key() {
    assert_eq!(workflows::hook_problems(), Vec::<String>::new());
    assert!(workflows::hook("test.record").is_some());
    assert!(workflows::hooks().iter().any(|hook| hook.key == "test.fail"));
}

#[test]
fn every_artifact_type_has_at_most_one_workflow_chooser() {
    assert_eq!(workflows::chooser_problems(), Vec::<String>::new());
}

#[test]
fn the_manage_key_is_root_only() {
    let entry = app::roles::permissions().into_iter().find(|entry| entry.key == MANAGE);
    assert_eq!(entry.map(|entry| entry.root_only), Some(true));
}
