//! Append-only event log per artifact (#12, WI-04) over the Rust API,
//! REST and MCP, and the database's refusal of every change. The fixture
//! type `EV` exists only in this test binary: numbers 1 to 3 exist, 4
//! exists but only the account named [`ALLOWED`] sees it. The fixture type
//! `EVS` has scopes (#148): every account sees `EVS-1` and the scope
//! `space:open`, only [`ALLOWED`] sees `space:closed`. The pure rules are
//! tested in `crates/core/src/events_tests.rs`.

use app::events::log::scopes::{self, ScopeFuture, ScopeLookup, ScopedType};
use app::events::log::{self, AppendError, ArtifactEvent, PAGE};
use app::models::User;
use app::references::{ArtifactType, Badge, Lookup, ResolveFuture};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::InformationClass;
use ulb_core::events::{Actor, EventError, GITLAB, NewEvent, PLATFORM};
use ulb_core::registry::CORE;

const MODERN: &str = "2026-07-28";

/// The only account that sees `EV-4`.
const ALLOWED: &str = "Berechtigte Person";

inventory::submit! {
    ArtifactType { prefix: "EV", bundle: CORE, label: "Ereignisartefakt", class: InformationClass::V2, resolve: fixture }
}

inventory::submit! {
    ArtifactType { prefix: "EVS", bundle: CORE, label: "Artefakt mit Bereich", class: InformationClass::V2, resolve: fixture }
}

inventory::submit! {
    ScopedType { prefix: "EVS", visible: fixture_scopes }
}

const OPEN: &str = "space:open";
const CLOSED: &str = "space:closed";

fn fixture_scopes(lookup: ScopeLookup) -> ScopeFuture {
    Box::pin(async move {
        let allowed = User::find(lookup.user_id)
            .await?
            .is_some_and(|user| user.name == ALLOWED);
        Ok(lookup
            .scopes
            .into_iter()
            .filter(|scope| scope == OPEN || (scope == CLOSED && allowed))
            .collect())
    })
}

fn fixture(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let allowed = User::find(lookup.user_id)
            .await?
            .is_some_and(|user| user.name == ALLOWED);
        Ok(lookup
            .numbers
            .iter()
            .copied()
            .filter(|number| (1..=3).contains(number) || (*number == 4 && allowed))
            .map(|number| {
                (
                    number,
                    Badge {
                        title: format!("Artefakt {number}"),
                        summary: String::new(),
                        url: format!("/fixtures/{number}"),
                        class: InformationClass::V2,
                        space: None,
                    },
                )
            })
            .collect())
    })
}

fn change(id: &str, actor: Actor, before: Option<Value>, after: Option<Value>) -> NewEvent {
    NewEvent {
        artifact: id.parse().expect("valid ID"),
        actor,
        action: "status.changed".to_owned(),
        source: PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        before,
        after,
        scope: None,
    }
}

fn scoped(scope: &str, before: Option<Value>, after: Option<Value>) -> NewEvent {
    NewEvent {
        scope: Some(scope.to_owned()),
        ..change("EVS-1", Actor::System, before, after)
    }
}

async fn append(event: NewEvent) -> ArtifactEvent {
    log::append(event).await.expect("database").expect("valid event")
}

async fn user() -> User {
    User::factory().create().await.unwrap()
}

async fn get(app: &Application, user: &User, path: &str) -> (u16, Value) {
    let response = app.get(path).acting_as(user).header("accept", "application/json").await;
    (response.status().as_u16(), response.json())
}

async fn mcp_tool(app: &Application, user: &User, arguments: Value) -> Value {
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "events.history", "arguments": arguments,
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": MODERN,
                "io.modelcontextprotocol/clientCapabilities": {},
            },
        },
    });
    let response = app
        .post("/mcp")
        .acting_as(user)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", MODERN)
        .header("mcp-method", "tools/call")
        .header("mcp-name", "events.history")
        .json(request)
        .await;
    assert_eq!(response.status().as_u16(), 200);
    response.json()["result"].clone()
}

#[laravel::test]
async fn the_history_tells_who_what_when_before_and_after_req_wi_04_2_fea4(app: Application) {
    let editor = user().await;
    append(change(
        "EV-1",
        Actor::System,
        None,
        Some(json!({ "status": "open", "title": "A" })),
    ))
    .await;
    let stored = append(change(
        "EV-1",
        Actor::Account(editor.id),
        Some(json!({ "status": "open", "title": "A" })),
        Some(json!({ "status": "done", "title": "A" })),
    ))
    .await;
    append(change("EV-2", Actor::System, None, Some(json!({ "other": true })))).await;

    let (status, body) = get(&app, &editor, "/api/events/EV-1").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["badge"]["id"], "EV-1");
    let events = body["events"].as_array().expect("events");
    assert_eq!(events.len(), 2, "only the events of EV-1, newest first: {body}");
    let newest = &events[0];
    assert_eq!(newest["id"], stored.id);
    assert_eq!(newest["actor"], json!({ "kind": "account", "id": editor.id }));
    assert_eq!(newest["action"], "status.changed");
    assert_eq!(newest["source"], "platform");
    assert_eq!(newest["before"], json!({ "status": "open", "title": "A" }));
    assert_eq!(newest["after"], json!({ "status": "done", "title": "A" }));
    assert_eq!(newest["fields"], json!(["status"]));
    assert_eq!(newest["occurred_at"], newest["recorded_at"]);
    assert_eq!(newest["recorded_at"], stored.recorded_at.to_string());
    assert_eq!(events[1]["actor"], json!({ "kind": "system" }));
    assert_eq!(events[1]["before"], Value::Null);
    assert_eq!(body["next"], Value::Null);
}

#[laravel::test]
async fn a_gitlab_change_keeps_the_time_stamp_of_gitlab_req_wi_04_1_b76a(app: Application) {
    let viewer = user().await;
    let recorded = laravel::now().timestamp();
    let in_gitlab = recorded.as_millisecond() - 3 * 24 * 60 * 60 * 1000;
    let stored = append(NewEvent {
        actor: Actor::External("jdoe".to_owned()),
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(in_gitlab),
        ..change(
            "EV-1",
            Actor::System,
            Some(json!({ "title": "A" })),
            Some(json!({ "title": "B" })),
        )
    })
    .await;
    assert_eq!(stored.occurred_at.as_millisecond() / 1000, in_gitlab / 1000);
    assert!(stored.recorded_at > stored.occurred_at);

    let (_, body) = get(&app, &viewer, "/api/events/EV-1").await;
    let event = &body["events"][0];
    assert_eq!(event["source"], "gitlab");
    // `EV` has no owning unit and no bundle linked `jdoe`: the name is
    // hidden from a viewer without `org.people.view` at the root (#207).
    assert_eq!(event["actor"], json!({ "kind": "hidden" }));
    assert_eq!(event["occurred_at"], stored.occurred_at.to_string());
    assert_ne!(event["occurred_at"], event["recorded_at"]);

    let undated = NewEvent {
        source: GITLAB.to_owned(),
        ..change("EV-1", Actor::System, None, None)
    };
    assert_eq!(
        log::append(undated).await.expect("database").err(),
        Some(AppendError::Rule(EventError::MissingTime("gitlab".to_owned())))
    );
}

#[laravel::test]
async fn the_database_refuses_to_update_an_event(_app: Application) {
    let stored = append(change("EV-1", Actor::System, None, Some(json!({ "a": 1 })))).await;
    let id = stored.id;
    let result = db::query!("UPDATE artifact_events SET action = 'forged' WHERE id = {id}")
        .statement()
        .await;
    let error = result.expect_err("an UPDATE must fail");
    assert!(error.to_string().contains("append-only"), "{error}");
}

#[laravel::test]
async fn the_database_refuses_to_delete_an_event(_app: Application) {
    let stored = append(change("EV-1", Actor::System, None, Some(json!({ "a": 1 })))).await;
    let id = stored.id;
    let result = db::query!("DELETE FROM artifact_events WHERE id = {id}")
        .statement()
        .await;
    let error = result.expect_err("a DELETE must fail");
    assert!(error.to_string().contains("append-only"), "{error}");
}

#[laravel::test]
async fn the_database_refuses_to_truncate_the_log(_app: Application) {
    append(change("EV-1", Actor::System, None, Some(json!({ "a": 1 })))).await;
    let error = db::query!("TRUNCATE artifact_events")
        .statement()
        .await
        .expect_err("a TRUNCATE must fail");
    assert!(error.to_string().contains("append-only"), "{error}");
}

#[laravel::test]
async fn the_model_cannot_delete_an_event_either(_app: Application) {
    let stored = append(change("EV-1", Actor::System, None, Some(json!({ "a": 1 })))).await;
    let error = stored.delete().await.expect_err("a model delete must fail");
    assert!(error.to_string().contains("append-only"), "{error}");
}

#[laravel::test]
async fn an_event_of_an_unknown_type_or_against_the_rules_is_not_stored(app: Application) {
    let unknown = log::append(change("ZZ-1", Actor::System, None, Some(json!(1))))
        .await
        .expect("database")
        .err();
    assert_eq!(unknown, Some(AppendError::UnknownType("ZZ".to_owned())));
    let same = log::append(change("EV-1", Actor::System, Some(json!(1)), Some(json!(1))))
        .await
        .expect("database")
        .err();
    assert_eq!(same, Some(AppendError::Rule(EventError::NoChange)));
    app.assert_database_count("artifact_events", 0).await;
}

#[laravel::test]
async fn a_hidden_artifact_keeps_its_history_hidden(app: Application) {
    let viewer = user().await;
    let allowed = create!(User::factory() { name: ALLOWED.to_owned() }).await.unwrap();
    append(change("EV-4", Actor::System, None, Some(json!({ "secret": "x" })))).await;

    let hidden = get(&app, &viewer, "/api/events/EV-4").await;
    let unknown = get(&app, &viewer, "/api/events/EV-9").await;
    let malformed = get(&app, &viewer, "/api/events/nonsense").await;
    assert_eq!(hidden.0, 404);
    assert_eq!(hidden, unknown, "a hidden artifact answers like a missing one");
    assert_eq!(hidden, malformed);
    assert!(!hidden.1.to_string().contains("secret"));
    let mcp = mcp_tool(&app, &viewer, json!({ "reference": "EV-4" })).await;
    assert!(!mcp.to_string().contains("secret"), "{mcp}");

    let (status, body) = get(&app, &allowed, "/api/events/EV-4").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["events"][0]["after"], json!({ "secret": "x" }));
}

#[laravel::test]
async fn the_history_comes_in_pages(app: Application) {
    let viewer = user().await;
    for step in 0..=PAGE {
        append(change("EV-3", Actor::System, None, Some(json!({ "step": step })))).await;
    }
    let (_, first) = get(&app, &viewer, "/api/events/EV-3").await;
    let events = first["events"].as_array().expect("events");
    assert_eq!(events.len() as u64, PAGE);
    assert_eq!(events[0]["after"], json!({ "step": PAGE }));
    let next = first["next"].as_u64().expect("a next page");
    assert_eq!(Some(next), events.last().and_then(|event| event["id"].as_u64()));

    let (_, second) = get(&app, &viewer, &format!("/api/events/EV-3?before={next}")).await;
    assert_eq!(second["events"].as_array().map(Vec::len), Some(1));
    assert_eq!(second["events"][0]["after"], json!({ "step": 0 }));
    assert_eq!(second["next"], Value::Null);

    for bad in ["0", "-1", "x"] {
        let (status, _) = get(&app, &viewer, &format!("/api/events/EV-3?before={bad}")).await;
        assert_eq!(status, 422, "before={bad}");
    }
}

#[laravel::test]
async fn mcp_gives_the_same_answers_as_rest(app: Application) {
    let viewer = user().await;
    append(change("EV-1", Actor::System, None, Some(json!({ "a": 1 })))).await;
    append(change(
        "EV-1",
        Actor::System,
        Some(json!({ "a": 1 })),
        Some(json!({ "a": 2 })),
    ))
    .await;

    let (_, rest) = get(&app, &viewer, "/api/events/EV-1").await;
    let mcp = mcp_tool(&app, &viewer, json!({ "reference": "EV-1" })).await;
    assert_eq!(mcp["structuredContent"], rest);

    let older = rest["events"][0]["id"].as_u64().expect("id");
    let (_, rest) = get(&app, &viewer, &format!("/api/events/EV-1?before={older}")).await;
    let mcp = mcp_tool(&app, &viewer, json!({ "reference": "EV-1", "before": older })).await;
    assert_eq!(mcp["structuredContent"], rest);

    let hidden = mcp_tool(&app, &viewer, json!({ "reference": "EV-9" })).await;
    assert_eq!(hidden["isError"], true);
    assert_eq!(hidden["structuredContent"]["status"], 404);
}

#[laravel::test]
async fn nobody_can_write_events_through_rest(app: Application) {
    let viewer = user().await;
    for method in ["POST", "PUT", "PATCH", "DELETE"] {
        let request = match method {
            "POST" => app.post("/api/events/EV-1"),
            "PUT" => app.put("/api/events/EV-1"),
            "PATCH" => app.patch("/api/events/EV-1"),
            _ => app.delete("/api/events/EV-1"),
        };
        let status = request
            .acting_as(&viewer)
            .header("accept", "application/json")
            .await
            .status()
            .as_u16();
        assert_eq!(status, 405, "{method}");
    }
}

#[laravel::test]
async fn guests_get_nothing(app: Application) {
    let response = app.get("/api/events/EV-1").header("accept", "application/json").await;
    assert_eq!(response.status().as_u16(), 401);
}

#[laravel::test]
async fn a_time_stamp_beyond_the_calendar_is_not_stored(app: Application) {
    let ancient = NewEvent {
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(i64::MIN),
        ..change("EV-1", Actor::System, None, Some(json!(1)))
    };
    let refused = log::append(ancient).await.expect("database").err();
    assert_eq!(refused, Some(AppendError::Time));
    app.assert_database_count("artifact_events", 0).await;
}

#[laravel::test]
async fn a_repeated_gitlab_sync_stores_a_change_once(app: Application) {
    let at = laravel::now().timestamp().as_millisecond() - 60_000;
    let synced = || NewEvent {
        actor: Actor::External("jdoe".to_owned()),
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(at),
        external_id: Some("note-4711".to_owned()),
        ..change(
            "EV-1",
            Actor::System,
            Some(json!({ "title": "A" })),
            Some(json!({ "title": "B" })),
        )
    };
    let first = append(synced()).await;
    let again = append(synced()).await;
    assert_eq!(again.id, first.id);
    app.assert_database_count("artifact_events", 1).await;

    let other = append(NewEvent {
        external_id: Some("note-4712".to_owned()),
        ..synced()
    })
    .await;
    assert_ne!(other.id, first.id);
    let platform = append(change(
        "EV-1",
        Actor::System,
        Some(json!({ "title": "B" })),
        Some(json!({ "title": "C" })),
    ))
    .await;
    let platform_again = append(change(
        "EV-1",
        Actor::System,
        Some(json!({ "title": "B" })),
        Some(json!({ "title": "C" })),
    ))
    .await;
    assert_ne!(
        platform.id, platform_again.id,
        "platform events have no external ID and are all kept"
    );
    app.assert_database_count("artifact_events", 4).await;
}

#[laravel::test]
async fn values_show_only_to_viewers_of_the_scope_at_event_time(app: Application) {
    let viewer = user().await;
    let allowed = create!(User::factory() { name: ALLOWED.to_owned() }).await.unwrap();
    let mover = user().await;
    append(scoped(CLOSED, None, Some(json!({ "title": "geheim" })))).await;
    append(scoped(
        CLOSED,
        Some(json!({ "title": "geheim" })),
        Some(json!({ "title": "vertraulich" })),
    ))
    .await;
    let id = "EVS-1".parse().expect("valid ID");
    let moved = log::moved(id, Actor::Account(mover.id), CLOSED, OPEN)
        .await
        .expect("database")
        .expect("a valid move");
    assert_eq!(moved.action, "scope.changed");
    assert_eq!(
        moved.scope.as_deref(),
        Some(CLOSED),
        "a move belongs to the scope it leaves"
    );
    append(scoped(
        OPEN,
        Some(json!({ "title": "vertraulich" })),
        Some(json!({ "title": "offen" })),
    ))
    .await;

    let (status, body) = get(&app, &viewer, "/api/events/EVS-1").await;
    assert_eq!(status, 200, "{body}");
    let events = body["events"].as_array().expect("events");
    assert_eq!(events.len(), 4, "{body}");
    assert_eq!(events[0]["values_hidden"], false);
    assert_eq!(
        events[0]["before"],
        json!({ "title": "vertraulich" }),
        "values in the open scope"
    );
    assert_eq!(events[0]["after"], json!({ "title": "offen" }));
    assert_eq!(events[1]["action"], "scope.changed");
    assert_eq!(
        events[1]["actor"],
        json!({ "kind": "hidden" }),
        "the viewer shares no unit with the mover (RCH-02, #163)"
    );
    let (_, own) = get(&app, &mover, "/api/events/EVS-1").await;
    assert_eq!(own["events"][1]["actor"], json!({ "kind": "account", "id": mover.id }));
    assert_eq!(events[1]["fields"], json!(["scope"]));
    assert_eq!(
        events[1]["values_hidden"], true,
        "the old scope is closed to the viewer"
    );
    for older in &events[1..] {
        assert_eq!(older["values_hidden"], true, "{older}");
        assert_eq!(older["before"], Value::Null);
        assert_eq!(older["after"], Value::Null);
        assert!(older["recorded_at"].is_string() && older["action"].is_string());
    }
    assert_eq!(events[2]["fields"], json!(["title"]), "field names stay visible");
    assert_eq!(events[3]["fields"], json!([]));
    let mcp = mcp_tool(&app, &viewer, json!({ "reference": "EVS-1" })).await;
    assert_eq!(mcp["structuredContent"], body, "same answer over MCP");
    for text in [body.to_string(), mcp.to_string()] {
        // Fixture words only; named plainly so code scanning does not take
        // them for credentials written to the log.
        for word in ["geheim", CLOSED] {
            assert!(!text.contains(word), "{word} must not be in the answer: {text}");
        }
    }

    let (status, body) = get(&app, &allowed, "/api/events/EVS-1").await;
    assert_eq!(status, 200, "{body}");
    let events = body["events"].as_array().expect("events");
    assert!(events.iter().all(|event| event["values_hidden"] == false), "{body}");
    assert_eq!(events[1]["before"], json!({ "scope": CLOSED }));
    assert_eq!(events[1]["after"], json!({ "scope": OPEN }));
    assert_eq!(events[3]["after"], json!({ "title": "geheim" }));
    let mcp = mcp_tool(&app, &allowed, json!({ "reference": "EVS-1" })).await;
    assert_eq!(mcp["structuredContent"], body, "same answer over MCP");
}

#[laravel::test]
async fn a_move_nobody_recorded_is_refused(app: Application) {
    append(scoped(CLOSED, None, Some(json!({ "title": "geheim" })))).await;
    let slipped = log::append(scoped(
        OPEN,
        Some(json!({ "title": "geheim" })),
        Some(json!({ "title": "offen" })),
    ))
    .await
    .expect("database")
    .err();
    assert_eq!(
        slipped,
        Some(AppendError::Rule(EventError::MovedWithoutEvent {
            current: CLOSED.to_owned(),
            named: OPEN.to_owned(),
        }))
    );
    let id: ulb_core::reference::RefId = "EVS-1".parse().expect("valid ID");
    let wrong_start = log::moved(id.clone(), Actor::System, OPEN, CLOSED)
        .await
        .expect("database")
        .err();
    assert!(
        matches!(
            wrong_start,
            Some(AppendError::Rule(EventError::MovedWithoutEvent { .. }))
        ),
        "a move starts where the artifact is: {wrong_start:?}"
    );
    app.assert_database_count("artifact_events", 1).await;
    log::moved(id.clone(), Actor::System, CLOSED, OPEN)
        .await
        .expect("database")
        .expect("a recorded move");
    append(scoped(
        OPEN,
        Some(json!({ "title": "geheim" })),
        Some(json!({ "title": "offen" })),
    ))
    .await;
    let back = log::append(scoped(CLOSED, None, Some(json!({ "x": 1 }))))
        .await
        .expect("database")
        .err();
    assert!(back.is_some(), "after the move the old scope is refused");
    app.assert_database_count("artifact_events", 3).await;
}

#[laravel::test]
async fn a_scoped_type_needs_a_scope_and_other_types_take_none(app: Application) {
    let missing = log::append(change("EVS-1", Actor::System, None, Some(json!(1))))
        .await
        .expect("database")
        .err();
    assert_eq!(missing, Some(AppendError::ScopeMissing("EVS".to_owned())));
    let unscoped = log::append(NewEvent {
        scope: Some(OPEN.to_owned()),
        ..change("EV-1", Actor::System, None, Some(json!(1)))
    })
    .await
    .expect("database")
    .err();
    assert_eq!(unscoped, Some(AppendError::NoScopes("EV".to_owned())));
    let invalid = log::append(scoped("Space", None, Some(json!(1))))
        .await
        .expect("database")
        .err();
    assert_eq!(invalid, Some(AppendError::Rule(EventError::Scope("Space".to_owned()))));
    app.assert_database_count("artifact_events", 0).await;
}

#[laravel::test]
async fn a_repeated_sync_after_a_move_still_returns_the_stored_change(_app: Application) {
    let first = append(NewEvent {
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(laravel::now().timestamp().as_millisecond() - 1_000),
        external_id: Some("gl-1".to_owned()),
        ..scoped(CLOSED, None, Some(json!({ "title": "geheim" })))
    })
    .await;
    log::moved("EVS-1".parse().expect("valid ID"), Actor::System, CLOSED, OPEN)
        .await
        .expect("database")
        .expect("a recorded move");
    let again = append(NewEvent {
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(laravel::now().timestamp().as_millisecond() - 1_000),
        external_id: Some("gl-1".to_owned()),
        ..scoped(CLOSED, None, Some(json!({ "title": "geheim" })))
    })
    .await;
    assert_eq!(again.id, first.id);
}

#[laravel::test]
async fn an_event_without_a_scope_of_a_scoped_type_shows_no_values(app: Application) {
    // Rows stored before a type had scopes have none: fail closed.
    let viewer = user().await;
    create!(ArtifactEvent {
        artifact_prefix: "EVS".to_owned(),
        artifact_number: 1,
        actor_id: None,
        actor_name: None,
        action: "created".to_owned(),
        source: PLATFORM.to_owned(),
        external_id: None,
        occurred_at: laravel::now().timestamp(),
        recorded_at: laravel::now().timestamp(),
        before: None,
        after: Some(laravel::db::Json(json!({ "title": "alt" }))),
        fields: laravel::db::Json(Vec::new()),
        scope: None,
    })
    .await
    .unwrap();
    let (_, body) = get(&app, &viewer, "/api/events/EVS-1").await;
    assert_eq!(body["events"][0]["values_hidden"], true, "{body}");
    assert_eq!(body["events"][0]["after"], Value::Null);
}

#[test]
fn every_owned_type_names_one_registered_artifact_type() {
    assert_eq!(log::owners::problems(), Vec::<String>::new());
    assert!(log::owners::of("ORG").is_some());
    assert!(log::owners::of("EV").is_none());
}

#[test]
fn every_scoped_type_names_one_registered_artifact_type() {
    assert_eq!(scopes::problems(), Vec::<String>::new());
    assert!(scopes::of("EVS").is_some());
    assert!(scopes::of("EV").is_none());
}

/// A session of its own on the test's database, outside the framework's
/// single test connection, to hold the lock of an artifact.
async fn second_session() -> laravel::db::sqlx::PgConnection {
    use laravel::db::sqlx::Connection as _;
    use laravel::db::sqlx::postgres::{PgConnectOptions, PgConnection};

    let database: String = db::query!("SELECT current_database()")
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

#[laravel::test]
async fn an_append_waits_for_the_lock_of_its_artifact(_app: Application) {
    // Without the lock, a move and an event in the old scope racing each
    // other could both pass the continuity check (#148). Here another
    // session holds the artifact's lock: the append must wait for it.
    use laravel::db::sqlx::Connection as _;

    let mut other = second_session().await;
    let id: ulb_core::reference::RefId = "EVS-1".parse().expect("valid ID");
    let (class, key) = (ulb_core::events::LOCK_CLASS, ulb_core::events::lock_key(&id));
    laravel::db::sqlx::query("SELECT pg_advisory_lock($1, $2)")
        .bind(class)
        .bind(key)
        .execute(&mut other)
        .await
        .expect("lock");

    let waiting = laravel::task::spawn(log::append(scoped(CLOSED, None, Some(json!({ "title": "a" })))));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "the append must wait for the artifact's lock");

    laravel::db::sqlx::query("SELECT pg_advisory_unlock($1, $2)")
        .bind(class)
        .bind(key)
        .execute(&mut other)
        .await
        .expect("unlock");
    let stored = tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
        .await
        .expect("the append goes on once the lock is free")
        .expect("task")
        .expect("database")
        .expect("valid event");
    assert_eq!(stored.scope.as_deref(), Some(CLOSED));
    other.close().await.expect("close");
}

#[laravel::test]
async fn another_artifact_does_not_wait(_app: Application) {
    use laravel::db::sqlx::Connection as _;

    let mut other = second_session().await;
    let held: ulb_core::reference::RefId = "EV-2".parse().expect("valid ID");
    laravel::db::sqlx::query("SELECT pg_advisory_lock($1, $2)")
        .bind(ulb_core::events::LOCK_CLASS)
        .bind(ulb_core::events::lock_key(&held))
        .execute(&mut other)
        .await
        .expect("lock");
    let stored = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        log::append(change("EV-1", Actor::System, None, Some(json!({ "a": 1 })))),
    )
    .await
    .expect("no wait for another artifact's lock")
    .expect("database")
    .expect("valid event");
    assert_eq!(stored.artifact_number, 1);
    other.close().await.expect("close");
}
