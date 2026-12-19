//! Chat (#30, CHT-01): a chat per space, a thread per artifact, threads
//! as blocks in the space chat, live delivery on the space's channel. The
//! pure rules are tested in `crates/bundles/chat/src/rules_tests.rs`;
//! these tests check the commands (REST and MCP), rights, the switch, the
//! broadcast and the page on the server.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::set_switch;
use app::spaces::Space;
use laravel::broadcast;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

/// A team with its space, a member of it, and a member of an institute
/// team who cannot see the space.
struct Fixture {
    team: OrgUnit,
    space: Space,
    member: User,
    other: User,
    stranger: User,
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

async fn join(unit: &OrgUnit, name: &str) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    let mut user = user;
    laravel::model::update!(user { name: name }).await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

async fn fixture() -> laravel::Result<Fixture> {
    let top = kind("directorate", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let institute_kind = kind("institute", true, false).await?;
    let root = unit(None, &top, "Organisation").await?;
    let team = unit(Some(&root), &team_kind, "Team Discovery").await?;
    let institute = unit(Some(&root), &institute_kind, "Institut").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institutsteam").await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await?;
    Ok(Fixture {
        member: join(&team, "Ada").await?,
        other: join(&team, "Grace").await?,
        stranger: join(&institute_team, "Fremd").await?,
        team,
        space,
    })
}

fn timeline_path(space: &Space) -> String {
    format!("/api/spaces/{}/chat", space.id)
}

fn post_path(space: &Space) -> String {
    format!("/api/spaces/{}/chat/messages", space.id)
}

async fn post(app: &Application, user: &User, space: &Space, body: Value) -> TestResponse {
    app.post(post_path(space)).acting_as(user).json(body).await
}

fn shape(timeline: &Value) -> Vec<String> {
    timeline["entries"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| match entry["kind"].as_str() {
                    Some("thread") => format!("{}×{}:{}", entry["artifact"], entry["count"], entry["last"]["body"]),
                    _ => format!("{}", entry["body"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[laravel::test]
async fn members_of_a_space_write_and_read_its_chat_req_cht_01_1_0bce(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    post(&app, &f.member, &f.space, json!({ "body": "  Guten Morgen  " }))
        .await
        .assert_created()
        .assert_json_fragment(
            json!({ "body": "Guten Morgen", "author": "Ada", "author_id": f.member.id, "thread": null }),
        );
    post(&app, &f.other, &f.space, json!({ "body": "Hallo Ada" }))
        .await
        .assert_created();
    let timeline = app
        .get(timeline_path(&f.space))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(shape(&timeline), ["\"Guten Morgen\"", "\"Hallo Ada\""]);
    assert_eq!(timeline["more"], false);
    assert_eq!(timeline["entries"][1]["author"], "Grace");
    app.assert_database_count("chat_messages", 2).await;
    Ok(())
}

#[laravel::test]
async fn threads_are_blocks_at_their_latest_message_req_cht_03_2_446f(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let artifact = format!("ORG-{}", f.team.id);
    for (body, thread) in [
        ("eins", None),
        ("zum Team", Some(artifact.as_str())),
        ("zwei", None),
        ("noch einmal zum Team", Some(artifact.as_str())),
    ] {
        let mut input = json!({ "body": body });
        if let Some(thread) = thread {
            input["thread"] = json!(thread);
        }
        post(&app, &f.member, &f.space, input).await.assert_created();
    }
    let timeline = app
        .get(timeline_path(&f.space))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(
        shape(&timeline),
        [
            "\"eins\"".to_owned(),
            "\"zwei\"".to_owned(),
            format!("\"{artifact}\"×2:\"noch einmal zum Team\"")
        ]
    );
    let thread = app
        .get(format!("/api/spaces/{}/chat/threads/{artifact}", f.space.id))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(thread["artifact"], artifact);
    assert_eq!(thread["more"], false);
    let bodies: Vec<&str> = thread["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["body"].as_str())
        .collect();
    assert_eq!(bodies, ["zum Team", "noch einmal zum Team"]);
    // A page keeps the newest entries and says that older ones exist.
    let page = app
        .get(format!("{}?limit=1", timeline_path(&f.space)))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(page["more"], true);
    assert_eq!(shape(&page), [format!("\"{artifact}\"×2:\"noch einmal zum Team\"")]);
    let one = app
        .get(format!("/api/spaces/{}/chat/threads/{artifact}?limit=1", f.space.id))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(one["more"], true);
    assert_eq!(one["messages"][0]["body"], "noch einmal zum Team");
    Ok(())
}

#[laravel::test]
async fn a_thread_needs_an_artifact_the_writer_sees_req_cht_03_1_0c1e(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    post(
        &app,
        &f.member,
        &f.space,
        json!({ "body": "x", "thread": "ORG-999999" }),
    )
    .await
    .assert_not_found()
    .assert_see(app::references::NOT_FOUND);
    post(
        &app,
        &f.member,
        &f.space,
        json!({ "body": "x", "thread": "kein Artefakt" }),
    )
    .await
    .assert_unprocessable()
    .assert_see("ist keine Artefakt-ID");
    // Reading belongs to the space: an artifact the reader cannot see has
    // an empty thread unless someone who sees it wrote there.
    app.get(format!("/api/spaces/{}/chat/threads/ORG-999999", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "artifact": "ORG-999999", "messages": [], "more": false }));
    app.get(format!("/api/spaces/{}/chat/threads/WI-0", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_not_found();
    app.assert_database_count("chat_messages", 0).await;
    Ok(())
}

#[laravel::test]
async fn empty_and_too_long_messages_are_refused(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    post(&app, &f.member, &f.space, json!({ "body": " \n " }))
        .await
        .assert_unprocessable()
        .assert_see("Die Nachricht ist leer.");
    let long = "a".repeat(ulb_bundle_chat::rules::MAX_BODY_CHARS + 1);
    post(&app, &f.member, &f.space, json!({ "body": long }))
        .await
        .assert_unprocessable()
        .assert_see("höchstens 4000");
    app.assert_database_count("chat_messages", 0).await;
    Ok(())
}

#[laravel::test]
async fn who_cannot_see_the_space_neither_reads_nor_writes(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    post(&app, &f.member, &f.space, json!({ "body": "intern" }))
        .await
        .assert_created();
    post(&app, &f.stranger, &f.space, json!({ "body": "von außen" }))
        .await
        .assert_not_found();
    app.get(timeline_path(&f.space))
        .acting_as(&f.stranger)
        .await
        .assert_not_found();
    app.get(format!("/api/spaces/{}/chat/threads/ORG-{}", f.space.id, f.team.id))
        .acting_as(&f.stranger)
        .await
        .assert_not_found();
    app.get(format!("/chat/spaces/{}", f.space.id))
        .acting_as(&f.stranger)
        .await
        .assert_not_found();
    // An unknown space answers alike.
    app.get("/api/spaces/999999/chat")
        .acting_as(&f.member)
        .await
        .assert_not_found();
    assert!(!app::bundles::chat::authorize_channel(&f.stranger, f.space.id).await?);
    assert!(!app::bundles::chat::authorize_channel(&f.member, 999_999).await?);
    assert!(app::bundles::chat::authorize_channel(&f.member, f.space.id).await?);
    app.assert_database_count("chat_messages", 1).await;
    Ok(())
}

#[laravel::test]
async fn the_switch_of_the_space_blocks_the_chat(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    set_switch(app::bundles::chat::KEY, f.space.id, false).await?;
    post(&app, &f.member, &f.space, json!({ "body": "aus" }))
        .await
        .assert_forbidden()
        .assert_see("bundle `chat` is switched off");
    app.get(timeline_path(&f.space))
        .acting_as(&f.member)
        .await
        .assert_forbidden();
    app.get(format!("/chat/spaces/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_not_found();
    assert!(!app::bundles::chat::authorize_channel(&f.member, f.space.id).await?);
    let slots = app
        .get(format!("/api/spaces/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json()["slots"]
        .clone();
    assert!(!slots.to_string().contains("chat"), "{slots}");
    app.assert_database_count("chat_messages", 0).await;
    Ok(())
}

#[laravel::test]
async fn the_chat_page_names_the_space_for_the_chat_column(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    app.get(format!("/chat/spaces/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("chat/Show")
        .equals("space.name", "Discovery")
        .equals("chat", json!({ "space_id": f.space.id }));
    app.get("/chat/spaces/abc")
        .acting_as(&f.member)
        .await
        .assert_not_found();
    let slots = app
        .get(format!("/api/spaces/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json()["slots"]
        .clone();
    assert!(
        slots
            .as_array()
            .unwrap()
            .contains(&json!({ "slot": "chat", "href": format!("/chat/spaces/{}", f.space.id) })),
        "{slots}"
    );
    Ok(())
}

#[laravel::test]
async fn a_new_message_is_published_on_the_space_channel(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let broadcasts = broadcast::fake();
    let posted = post(&app, &f.member, &f.space, json!({ "body": "live" }))
        .await
        .assert_created()
        .json();
    let records = broadcasts.broadcast_named("chat.message");
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].channels,
        [format!("private-{}", ulb_bundle_chat::rules::channel(f.space.id))]
    );
    // The payload is the message as the timeline shows it, nothing more.
    assert_eq!(records[0].payload, posted);
    Ok(())
}

#[laravel::test]
async fn rest_and_mcp_answer_alike(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let store = app::registry::command("chat.messages.store").unwrap();
    let timeline = app::registry::command("chat.timeline").unwrap();
    let thread = app::registry::command("chat.threads.show").unwrap();
    let artifact = format!("ORG-{}", f.team.id);
    let (status, rest_message) = doors::rest(
        &app,
        &f.member,
        store,
        &json!({ "space_id": f.space.id, "body": "über REST", "thread": artifact }),
    )
    .await;
    assert_eq!(status, 201, "{rest_message}");
    let (status, mcp_message) = doors::tool(
        &app,
        &f.member,
        store,
        &json!({ "space_id": f.space.id, "body": "über MCP", "thread": artifact }),
    )
    .await;
    assert_eq!(status, 201, "{mcp_message}");
    assert_eq!(mcp_message["author"], rest_message["author"]);
    for (command, input) in [
        (timeline, json!({ "space_id": f.space.id })),
        (thread, json!({ "space_id": f.space.id, "artifact": artifact })),
    ] {
        let by_rest = doors::rest(&app, &f.other, command, &input).await;
        let by_mcp = doors::tool(&app, &f.other, command, &input).await;
        assert_eq!(by_rest, by_mcp, "{}", command.name);
        assert_eq!(by_rest.0, 200);
    }
    // Refusals agree too.
    let hidden = json!({ "space_id": f.space.id });
    assert_eq!(doors::rest(&app, &f.stranger, timeline, &hidden).await.0, 404);
    assert_eq!(doors::tool(&app, &f.stranger, timeline, &hidden).await.0, 404);
    let empty = json!({ "space_id": f.space.id, "body": " " });
    assert_eq!(doors::rest(&app, &f.member, store, &empty).await.0, 422);
    assert_eq!(doors::tool(&app, &f.member, store, &empty).await.0, 422);
    Ok(())
}

#[laravel::test]
async fn older_pages_are_reached_with_before(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let artifact = format!("ORG-{}", f.team.id);
    let mut ids = Vec::new();
    for (body, thread) in [
        ("1", None),
        ("2", Some(&artifact)),
        ("3", None),
        ("4", Some(&artifact)),
        ("5", None),
    ] {
        let mut input = json!({ "body": body });
        if let Some(thread) = thread {
            input["thread"] = json!(thread);
        }
        ids.push(
            post(&app, &f.member, &f.space, input).await.assert_created().json()["id"]
                .as_u64()
                .unwrap(),
        );
    }
    let page = |query: String| {
        let request = app
            .get(format!("{}?{query}", timeline_path(&f.space)))
            .acting_as(&f.other);
        async move { request.await.assert_ok().json() }
    };
    let newest = page("limit=2".into()).await;
    assert_eq!(shape(&newest), [format!("\"{artifact}\"×2:\"4\""), "\"5\"".to_owned()]);
    assert_eq!(newest["more"], true);
    // A `before` beyond any id means the newest page.
    assert_eq!(page(format!("limit=2&before={}", u64::MAX)).await, newest);
    // Before the thread block's latest message (4): the plain 1 and 3 remain.
    let older = page(format!("limit=2&before={}", ids[3])).await;
    assert_eq!(shape(&older), ["\"1\"", "\"3\""]);
    assert_eq!(older["more"], false);
    let thread = app
        .get(format!(
            "/api/spaces/{}/chat/threads/{artifact}?before={}",
            f.space.id, ids[3]
        ))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(thread["messages"].as_array().map(Vec::len), Some(1));
    assert_eq!(thread["messages"][0]["body"], "2");
    Ok(())
}

/// RCH-02: a member of a unit above a team sees the team's space, but not who
/// writes in it; the team itself sees every author.
#[laravel::test]
async fn authors_are_named_only_to_who_sees_the_team(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    // The root's member sees the space (subtree), not the persons of the team.
    let root = OrgUnit::query()
        .filter(OrgUnit::parent_id.is_null())
        .first()
        .await?
        .unwrap();
    let above = join(&root, "Leitung oben").await?;
    let artifact = format!("ORG-{}", f.team.id);
    post(&app, &f.member, &f.space, json!({ "body": "im Raum" }))
        .await
        .assert_created();
    post(
        &app,
        &f.member,
        &f.space,
        json!({ "body": "im Thread", "thread": artifact }),
    )
    .await
    .assert_created();

    let seen = app
        .get(timeline_path(&f.space))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert_eq!(seen["entries"][0]["author"], "Ada");
    assert_eq!(seen["entries"][1]["last"]["author"], "Ada");

    let hidden = app
        .get(timeline_path(&f.space))
        .acting_as(&above)
        .await
        .assert_ok()
        .json();
    assert!(!hidden.to_string().contains("Ada"), "{hidden}");
    assert_eq!(hidden["entries"][0]["author_id"], Value::Null);
    assert_eq!(hidden["entries"][1]["last"]["author_id"], Value::Null);
    let thread = app
        .get(format!("/api/spaces/{}/chat/threads/{artifact}", f.space.id))
        .acting_as(&above)
        .await
        .assert_ok()
        .json();
    assert!(!thread.to_string().contains("Ada"), "{thread}");
    // Their own message keeps their name; the live channel is not theirs.
    post(&app, &above, &f.space, json!({ "body": "von oben" }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "author": "Leitung oben" }));
    assert!(!app::bundles::chat::authorize_channel(&above, f.space.id).await?);
    assert!(app::bundles::chat::authorize_channel(&f.other, f.space.id).await?);
    Ok(())
}

/// A live server that nobody runs, with a key and secret built at run
/// time (as in `tests/live.rs`): enough for `/broadcasting/auth` to sign.
fn with_live_server() -> Application {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    let seed = format!("{:x}{nanos:x}", std::process::id());
    app::testing::configure()
        .with_env("BROADCAST_CONNECTION", "reverb")
        .with_env("REVERB_APP_ID", "ulb")
        .with_env("REVERB_APP_KEY", format!("k{seed}"))
        .with_env("REVERB_APP_SECRET", format!("s{seed}{seed}"))
        .with_env("REVERB_HOST", "127.0.0.1")
        .with_env("REVERB_PORT", "9")
        .create()
}

/// Whether the browser's door (`/broadcasting/auth`) lets `user` subscribe
/// to the chat channel of `space_id`; it must decide exactly like
/// [`app::bundles::chat::authorize_channel`], so a check that only the
/// function knows cannot drift from what the live server is told.
async fn subscribes(app: &Application, user: &User, space_id: u64) -> laravel::Result<bool> {
    let response = app
        .post("/broadcasting/auth")
        .acting_as(user)
        .json(json!({ "socket_id": "3.97", "channel_name": format!("private-spaces.{space_id}.chat") }))
        .await;
    let status = response.status().as_u16();
    assert!(status == 200 || status == 403, "status {status}");
    let granted = status == 200;
    if granted {
        assert!(response.json()["auth"].as_str().is_some_and(|auth| auth.contains(':')));
    }
    assert_eq!(
        granted,
        app::bundles::chat::authorize_channel(user, space_id).await?,
        "door and rule disagree"
    );
    Ok(granted)
}

#[laravel::test(app = with_live_server)]
async fn the_live_channel_door_decides_like_the_rule(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    assert!(subscribes(&app, &f.member, f.space.id).await?);
    assert!(subscribes(&app, &f.other, f.space.id).await?);
    assert!(!subscribes(&app, &f.stranger, f.space.id).await?);
    assert!(!subscribes(&app, &f.member, 999_999).await?);
    set_switch(app::bundles::chat::KEY, f.space.id, false).await?;
    assert!(!subscribes(&app, &f.member, f.space.id).await?);
    Ok(())
}
