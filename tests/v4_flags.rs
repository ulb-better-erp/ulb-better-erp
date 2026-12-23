//! Flag "möglicherweise V4" (#116, SEC-06) over REST, MCP and the forms.
//! The fixture type `VF` (core, class V2) exists only in this test binary;
//! its numbers 1 to 50 exist and every account sees them. The pure state
//! machine is tested in `crates/core/src/v4_flag.rs`.

use app::events::log::ArtifactEvent;
use app::events::log::scopes::{ScopeFuture, ScopeLookup, ScopedType};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::references::{ArtifactType, Badge, Lookup, ResolveFuture};
use app::roles::{Role, RoleAssignment, RolePermission};
use app::v4_flags::{REVIEW, V4Flag, V4FlagAudit};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::InformationClass;
use ulb_core::registry::CORE;

const MODERN: &str = "2026-07-28";

inventory::submit! {
    ArtifactType { prefix: "VF", bundle: CORE, label: "Prüfartefakt", class: InformationClass::V2, resolve: fixture }
}

inventory::submit! {
    ArtifactType { prefix: "VS", bundle: CORE, label: "Prüfartefakt mit Raum", class: InformationClass::V2, resolve: fixture }
}

inventory::submit! {
    ScopedType { prefix: "VS", visible: every_scope }
}

fn every_scope(lookup: ScopeLookup) -> ScopeFuture {
    Box::pin(async move { Ok(lookup.scopes) })
}

fn fixture(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        Ok(lookup
            .numbers
            .iter()
            .copied()
            .filter(|number| (1..=50).contains(number))
            .map(|number| {
                (
                    number,
                    Badge {
                        title: format!("Eintrag {number}"),
                        summary: String::new(),
                        url: format!("/references/X-{number}"),
                        class: InformationClass::V2,
                        space: None,
                    },
                )
            })
            .collect())
    })
}

/// The organisation's root unit and an account holding the review key there.
struct Org {
    root: OrgUnit,
    child: OrgUnit,
    grandchild: OrgUnit,
    reviewer: User,
}

async fn org() -> Org {
    let kind = create!(OrgUnitKind {
        key: "ebene",
        label: "Ebene",
        isolated: false,
        owns_services: false
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: None,
        kind_id: kind.id,
        name: "Wurzel"
    })
    .await
    .unwrap();
    let child = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind.id,
        name: "Abteilung"
    })
    .await
    .unwrap();
    let grandchild = create!(OrgUnit {
        parent_id: Some(child.id),
        kind_id: kind.id,
        name: "Team"
    })
    .await
    .unwrap();
    let reviewer = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: root.id,
        user_id: reviewer.id
    })
    .await
    .unwrap();
    let role = create!(Role {
        org_unit_id: root.id,
        name: "Prüfung"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: REVIEW
    })
    .await
    .unwrap();
    create!(RoleAssignment {
        role_id: role.id,
        user_id: reviewer.id,
        org_unit_id: root.id
    })
    .await
    .unwrap();
    Org {
        root,
        child,
        grandchild,
        reviewer,
    }
}

async fn user() -> User {
    User::factory().create().await.unwrap()
}

/// An account that belongs to `unit`, without any role.
async fn member_of(unit: &OrgUnit) -> User {
    let user = user().await;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

async fn get(app: &Application, user: &User, path: &str) -> (u16, Value) {
    let response = app.get(path).acting_as(user).header("accept", "application/json").await;
    (response.status().as_u16(), response.json())
}

async fn post(app: &Application, user: &User, path: &str, body: Value) -> (u16, Value) {
    let response = app
        .post(path)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await;
    (response.status().as_u16(), response.json())
}

async fn badges(app: &Application, user: &User, ids: &str) -> Vec<String> {
    let (_, body) = get(app, user, &format!("/api/references?ids={ids}")).await;
    body["badges"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|badge| badge["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

async fn mcp_tool(app: &Application, user: &User, name: &str, arguments: Value) -> Value {
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": name, "arguments": arguments,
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
        .header("mcp-name", name)
        .json(request)
        .await;
    assert_eq!(response.status().as_u16(), 200);
    response.json()["result"].clone()
}

async fn events_of(number: u64) -> Vec<ArtifactEvent> {
    ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq("VF") & ArtifactEvent::artifact_number.eq(number))
        .order_by(ArtifactEvent::id)
        .get()
        .await
        .unwrap()
}

#[laravel::test]
async fn a_flag_hides_the_artifact_for_everyone_but_the_reviewer(app: Application) {
    let org = org().await;
    let flagger = user().await;
    let other = user().await;
    let (status, body) = post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-1" })).await;
    assert_eq!((status, body), (201, json!({ "flagged": "VF-1" })));

    for viewer in [&flagger, &other] {
        assert_eq!(badges(&app, viewer, "VF-1,VF-2").await, ["VF-2"], "hidden in badges");
        assert_eq!(
            get(&app, viewer, "/api/references/VF-1").await.0,
            404,
            "hidden in detail"
        );
        assert_eq!(get(&app, viewer, "/api/events/VF-1").await.0, 404, "hidden in history");
        app.get("/references/VF-1").acting_as(viewer).await.assert_status(404);
    }
    assert_eq!(badges(&app, &org.reviewer, "VF-1,VF-2").await, ["VF-1", "VF-2"]);
    assert_eq!(get(&app, &org.reviewer, "/api/references/VF-1").await.0, 200);

    let rows = V4Flag::all().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].artifact_prefix.as_str(),
            rows[0].artifact_number,
            rows[0].state.as_str(),
            rows[0].flagged_by
        ),
        ("VF", 1, "flagged", flagger.id)
    );
}

/// A technical account never sees a flagged artifact, even with the review
/// key: its token feeds Airflow's bronze layer and zone V3, and the next
/// run must drop the artifact from every layer (B10, #376).
#[laravel::test]
async fn a_technical_account_never_reviews_even_with_the_key(app: Application) {
    let org = org().await;
    let token = app::registry::reader::issue("airflow@bi.example.test", "Airflow (BI)")
        .await
        .unwrap()
        .unwrap();
    let bot = User::first_where(User::email.eq("airflow@bi.example.test"))
        .await
        .unwrap()
        .unwrap();
    let role = Role::first_where(Role::name.eq("Prüfung")).await.unwrap().unwrap();
    let key = RolePermission::first_where(RolePermission::role_id.eq(role.id) & RolePermission::permission.eq(REVIEW))
        .await
        .unwrap();
    assert!(key.is_some(), "the role carries the review key");
    create!(RoleAssignment {
        role_id: role.id,
        user_id: bot.id,
        org_unit_id: org.root.id
    })
    .await
    .unwrap();
    let seen = async |reference: &str| {
        app.get(format!("/api/references/{reference}"))
            .header("authorization", format!("Bearer {token}"))
            .header("accept", "application/json")
            .await
            .status()
            .as_u16()
    };
    assert!(app::v4_flags::is_reviewer(org.reviewer.id).await.unwrap());
    assert!(
        !app::v4_flags::is_reviewer(bot.id).await.unwrap(),
        "holds the key, but is technical"
    );
    assert_eq!(seen("VF-1").await, 200, "nothing flagged yet");
    let flagger = user().await;
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-1" }))
            .await
            .0,
        201
    );
    assert_eq!((seen("VF-1").await, seen("VF-2").await), (404, 200));
    assert_eq!(get(&app, &org.reviewer, "/api/references/VF-1").await.0, 200);
}

#[laravel::test]
async fn a_hidden_or_unknown_artifact_cannot_be_flagged_and_a_second_flag_is_refused(app: Application) {
    let org = org().await;
    let flagger = user().await;
    for reference in ["VF-51", "XX-1", "nonsense", ""] {
        let (status, _) = post(&app, &flagger, "/api/v4-flags", json!({ "reference": reference })).await;
        assert_eq!(status, 404, "{reference}");
    }
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-3" }))
            .await
            .0,
        201
    );
    // The flagger no longer sees it: the same 404 as for any hidden artifact.
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-3" }))
            .await
            .0,
        404
    );
    // The reviewer sees it and learns it is flagged already.
    assert_eq!(
        post(&app, &org.reviewer, "/api/v4-flags", json!({ "reference": "VF-3" }))
            .await
            .0,
        409
    );
    assert_eq!(V4Flag::all().await.unwrap().len(), 1);
}

#[laravel::test]
async fn every_step_is_in_the_event_log_with_the_framework_time_and_the_actor(app: Application) {
    let org = org().await;
    let flagger = user().await;
    app.travel(3.days());
    let before = laravel::now().timestamp().as_millisecond();
    post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-4" })).await;
    post(
        &app,
        &org.reviewer,
        "/api/v4-flags/VF-4/lower",
        json!({ "class": "V1" }),
    )
    .await;
    post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-4" })).await;
    post(&app, &org.reviewer, "/api/v4-flags/VF-4/delete", json!({})).await;

    let audit = V4FlagAudit::query().order_by(V4FlagAudit::id).get().await.unwrap();
    let steps: Vec<(&str, u64, Option<&str>)> = audit
        .iter()
        .map(|a| (a.action.as_str(), a.actor_id, a.class.as_deref()))
        .collect();
    assert_eq!(
        steps,
        [
            ("v4.flagged", flagger.id, None),
            ("v4.lowered", org.reviewer.id, Some("V1")),
            ("v4.flagged", flagger.id, None),
            ("v4.deleted", org.reviewer.id, None),
        ]
    );
    let now = laravel::now().timestamp().as_millisecond();
    for step in &audit {
        let at = step.recorded_at.as_millisecond();
        assert!(at >= before && at <= now, "Laravel's clock");
    }

    // The artifact's history shows the steps, but not who flagged.
    let events = events_of(4).await;
    let steps: Vec<(&str, Option<u64>)> = events.iter().map(|e| (e.action.as_str(), e.actor_id)).collect();
    assert_eq!(
        steps,
        [
            ("v4.flagged", None),
            ("v4.lowered", Some(org.reviewer.id)),
            ("v4.flagged", None),
            ("v4.deleted", Some(org.reviewer.id)),
        ]
    );
    for event in &events {
        let at = event.recorded_at.as_millisecond();
        assert!(at >= before && at <= now, "Laravel's clock");
    }
    assert_eq!(
        events[1].after.as_ref().map(|after| after.0.clone()),
        Some(json!({ "v4_flag": "clear", "class": "V1" }))
    );
}

#[laravel::test]
async fn the_reviewer_lists_flags_and_lowers_one_which_is_visible_again(app: Application) {
    let org = org().await;
    let flagger = user().await;
    post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-5" })).await;
    post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-6" })).await;

    let (status, body) = get(&app, &org.reviewer, "/api/v4-flags").await;
    assert_eq!(status, 200, "{body}");
    let flags = body["flags"].as_array().unwrap();
    assert_eq!(flags.len(), 2);
    assert_eq!(flags[0]["reference"], "VF-5");
    assert_eq!(flags[0]["badge"]["title"], "Eintrag 5");
    assert!(
        flags[0].get("flagged_by").is_none(),
        "the flagger stays anonymous to the review"
    );
    assert_eq!(flags[0]["lower_to"], json!(["V1", "V2"]));

    // A class above the type or one the zone refuses is not offered.
    for class in ["V3", "V4", "X"] {
        let (status, _) = post(
            &app,
            &org.reviewer,
            "/api/v4-flags/VF-5/lower",
            json!({ "class": class }),
        )
        .await;
        assert_eq!(status, 422, "{class}");
    }
    let (status, body) = post(
        &app,
        &org.reviewer,
        "/api/v4-flags/VF-5/lower",
        json!({ "class": "V2" }),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "lowered": "VF-5", "class": "V2" })));
    assert_eq!(badges(&app, &flagger, "VF-5,VF-6").await, ["VF-5"]);
    assert_eq!(V4Flag::all().await.unwrap().len(), 1, "lowering removes the row");

    let (status, _) = post(&app, &org.reviewer, "/api/v4-flags/VF-6/delete", json!({})).await;
    assert_eq!(status, 200);
    assert!(
        badges(&app, &org.reviewer, "VF-6").await.is_empty(),
        "deleted is gone for the reviewer too"
    );
    let (_, body) = get(&app, &org.reviewer, "/api/v4-flags").await;
    assert_eq!(body, json!({ "flags": [] }));
    // A deleted or clear artifact is not under review any more.
    assert_eq!(
        post(&app, &org.reviewer, "/api/v4-flags/VF-6/delete", json!({}))
            .await
            .0,
        404
    );
    assert_eq!(
        post(&app, &org.reviewer, "/api/v4-flags/VF-7/delete", json!({}))
            .await
            .0,
        404
    );
    // Lowering what is not flagged is 404 too, whatever the class.
    for (reference, class) in [("VF-7", "V1"), ("VF-7", "V3"), ("XX-1", "V1"), ("nonsense", "V1")] {
        let path = format!("/api/v4-flags/{reference}/lower");
        assert_eq!(
            post(&app, &org.reviewer, &path, json!({ "class": class })).await.0,
            404,
            "{reference}"
        );
    }
    // Flagging a deleted artifact is refused like a hidden one.
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-6" }))
            .await
            .0,
        404
    );
}

#[laravel::test]
async fn only_the_review_role_lists_deletes_and_lowers(app: Application) {
    let org = org().await;
    let flagger = user().await;
    // A member of the root without the key is no reviewer.
    create!(OrgUnitMember {
        org_unit_id: org.root.id,
        user_id: flagger.id
    })
    .await
    .unwrap();
    post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-8" })).await;
    assert_eq!(get(&app, &flagger, "/api/v4-flags").await.0, 403);
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags/VF-8/delete", json!({})).await.0,
        403
    );
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags/VF-8/lower", json!({ "class": "V2" }))
            .await
            .0,
        403
    );
    app.get("/v4-flags").acting_as(&flagger).await.assert_status(403);
    assert_eq!(V4Flag::all().await.unwrap()[0].state, "flagged");
}

#[laravel::test]
async fn the_same_commands_work_over_mcp(app: Application) {
    let org = org().await;
    let flagger = user().await;
    let result = mcp_tool(&app, &flagger, "v4.flags.store", json!({ "reference": "VF-9" })).await;
    assert_ne!(result["isError"], json!(true), "{result}");
    let result = mcp_tool(&app, &flagger, "references.show", json!({ "reference": "VF-9" })).await;
    assert_eq!(result["isError"], json!(true), "hidden over MCP too: {result}");
    let result = mcp_tool(&app, &org.reviewer, "v4.flags.index", json!({})).await;
    assert_eq!(result["structuredContent"]["flags"][0]["reference"], "VF-9", "{result}");
    let result = mcp_tool(
        &app,
        &org.reviewer,
        "v4.flags.lower",
        json!({ "reference": "VF-9", "class": "V1" }),
    )
    .await;
    assert_ne!(result["isError"], json!(true), "{result}");
    let result = mcp_tool(&app, &flagger, "references.show", json!({ "reference": "VF-9" })).await;
    assert_ne!(result["isError"], json!(true), "visible again: {result}");
}

#[laravel::test]
async fn a_flagged_unit_leaves_the_chart_and_the_root_cannot_be_flagged(app: Application) {
    let org = org().await;
    let flagger = member_of(&org.child).await;
    let child = format!("ORG-{}", org.child.id);
    // The chart shows every unit to every account, so a unit is flagged
    // only from inside it or from above (#992): not without a unit, and
    // not from below. The refusal is that of an unknown reference.
    let unknown = post(&app, &flagger, "/api/v4-flags", json!({ "reference": "ORG-999999999" })).await;
    assert_eq!(unknown.0, 404);
    for outsider in [user().await, member_of(&org.grandchild).await] {
        let refused = post(&app, &outsider, "/api/v4-flags", json!({ "reference": child })).await;
        assert_eq!(refused, unknown, "an outsider flags the unit");
        assert_eq!(
            get(&app, &outsider, &format!("/api/org/units/{}", org.child.id))
                .await
                .0,
            200
        );
    }
    // The page offers the button to whoever may flag: not to an outsider,
    // not for the root, and for other types as before.
    let offered = [
        (&flagger, child.clone(), true),
        (&org.reviewer, child.clone(), true),
        (&flagger, format!("ORG-{}", org.root.id), false),
        (&flagger, "VF-1".to_owned(), true),
        (&flagger, "VF-x".to_owned(), false),
    ];
    for (account, reference, offer) in offered {
        let offers = app::v4_flags::offers_flag(account.id, &reference).await.unwrap();
        assert_eq!(offers, offer, "{reference}");
    }
    let outsider = user().await;
    assert!(!app::v4_flags::offers_flag(outsider.id, &child).await.unwrap());
    for (account, offer) in [(&outsider, false), (&flagger, true)] {
        app.get(format!("/references/{child}"))
            .acting_as(account)
            .await
            .assert_ok()
            .assert_inertia()
            .component("references/Show")
            .equals("flaggable", offer);
    }
    let (status, _) = post(
        &app,
        &flagger,
        "/api/v4-flags",
        json!({ "reference": format!("ORG-{}", org.root.id) }),
    )
    .await;
    assert_eq!(status, 422, "the root would hide the whole organisation");
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": child }))
            .await
            .0,
        201
    );

    let ids = |body: &Value| -> Vec<u64> {
        body.as_array()
            .into_iter()
            .flatten()
            .filter_map(|unit| unit["id"].as_u64())
            .collect()
    };
    let (_, chart) = get(&app, &flagger, "/api/org/units").await;
    assert_eq!(ids(&chart), [org.root.id], "the flagged unit and the unit below it");
    let path = format!("/api/org/units/{}", org.child.id);
    assert_eq!(get(&app, &flagger, &path).await.0, 404);
    let (_, chart) = get(&app, &org.reviewer, "/api/org/units").await;
    assert_eq!(ids(&chart), [org.root.id, org.child.id, org.grandchild.id]);
    assert_eq!(get(&app, &org.reviewer, &path).await.0, 200);
}

#[laravel::test]
async fn a_unit_below_a_flagged_one_is_hidden_with_it_and_cannot_be_a_parent(app: Application) {
    let org = org().await;
    let flagger = member_of(&org.child).await;
    let grandchild = format!("ORG-{}", org.grandchild.id);
    assert_eq!(
        badges(&app, &flagger, &grandchild).await,
        std::slice::from_ref(&grandchild)
    );
    post(
        &app,
        &flagger,
        "/api/v4-flags",
        json!({ "reference": format!("ORG-{}", org.child.id) }),
    )
    .await;

    assert!(
        badges(&app, &flagger, &grandchild).await.is_empty(),
        "the subtree is hidden"
    );
    let path = format!("/api/org/units/{}", org.grandchild.id);
    assert_eq!(get(&app, &flagger, &path).await.0, 404);
    assert_eq!(
        badges(&app, &org.reviewer, &grandchild).await,
        std::slice::from_ref(&grandchild)
    );

    // A hidden unit is refused as a new parent, before any rights check,
    // exactly like an unknown parent: the `exists` rule answers 422 (#600).
    let body = json!({ "parent_id": org.child.id, "kind_id": org.child.kind_id, "name": "Neu" });
    assert_eq!(post(&app, &flagger, "/api/org/units", body).await.0, 422);
    let response = app
        .patch(format!("/api/org/units/{}", org.root.id))
        .acting_as(&flagger)
        .header("accept", "application/json")
        .json(json!({ "parent_id": org.child.id }))
        .await;
    assert_eq!(response.status().as_u16(), 422);
}

#[laravel::test]
async fn the_forms_flag_and_review_like_the_commands(app: Application) {
    let org = org().await;
    let flagger = user().await;
    app.post("/v4-flags")
        .acting_as(&flagger)
        .from("/references/VF-10")
        .form([("reference", "VF-10")])
        .await
        .assert_redirect_to("/");
    app.get("/references/VF-10")
        .acting_as(&flagger)
        .await
        .assert_status(404);

    app.get("/v4-flags")
        .acting_as(&org.reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("v4/Index")
        .equals("flags.0.reference", "VF-10")
        .has_count("flags", 1);
    app.post("/v4-flags/VF-10/lower")
        .acting_as(&org.reviewer)
        .from("/v4-flags")
        .form([("class", "V2")])
        .await
        .assert_redirect_to("/v4-flags");
    app.get("/references/VF-10").acting_as(&flagger).await.assert_ok();

    app.post("/v4-flags")
        .acting_as(&flagger)
        .form([("reference", "VF-10")])
        .await;
    // The reviewer still sees it: a second press returns with a message, no error page.
    app.post("/v4-flags")
        .acting_as(&org.reviewer)
        .from("/references/VF-10")
        .form([("reference", "VF-10")])
        .await
        .assert_redirect_to("/references/VF-10");
    app.post("/v4-flags/VF-10/delete")
        .acting_as(&org.reviewer)
        .await
        .assert_redirect_to("/v4-flags");
    assert_eq!(V4Flag::all().await.unwrap()[0].state, "deleted");
}

/// Hidden means hidden (#600): the space of a flagged team (or of a team
/// below a flagged unit) is hidden with it, at `spaces.show` like a space
/// that does not exist and in `spaces.index`; the reviewer still sees it
/// with its team's name.
#[laravel::test]
async fn the_space_of_a_flagged_team_is_hidden_with_it(app: Application) {
    let org = org().await;
    let kind = create!(OrgUnitKind {
        key: "team",
        label: "Team",
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    let team = create!(OrgUnit {
        parent_id: Some(org.root.id),
        kind_id: kind.id,
        name: "Geheimes Team"
    })
    .await
    .unwrap();
    let member = user().await;
    create!(OrgUnitMember {
        org_unit_id: team.id,
        user_id: member.id
    })
    .await
    .unwrap();
    let space = app::spaces::create_space(team.id, "Raum", InformationClass::V2)
        .await
        .unwrap();
    let path = format!("/api/spaces/{}", space.id);
    assert_eq!(get(&app, &member, &path).await.1["team"]["name"], "Geheimes Team");

    post(
        &app,
        &member,
        "/api/v4-flags",
        json!({ "reference": format!("ORG-{}", team.id) }),
    )
    .await;
    let absent = get(&app, &member, "/api/spaces/999999999").await.0;
    assert_eq!(absent, 404);
    assert_eq!(get(&app, &member, &path).await.0, absent, "the space of a flagged team");
    let listed = get(&app, &member, "/api/spaces").await.1;
    assert!(
        listed
            .as_array()
            .is_some_and(|spaces| spaces.iter().all(|s| s["id"] != space.id)),
        "spaces.index lists the space of a flagged team: {listed}"
    );
    let reviewed = get(&app, &org.reviewer, "/api/spaces").await.1;
    let seen = reviewed
        .as_array()
        .and_then(|spaces| spaces.iter().find(|s| s["id"] == space.id))
        .unwrap_or_else(|| panic!("the reviewer lost the space: {reviewed}"));
    assert_eq!(seen["team"]["name"], "Geheimes Team");
    assert_eq!(get(&app, &org.reviewer, &path).await.0, 200);
}

#[laravel::test]
async fn a_type_with_scopes_logs_the_flag_in_the_current_scope(app: Application) {
    let org = org().await;
    let flagger = user().await;
    let created = app::events::log::append(ulb_core::events::NewEvent {
        artifact: "VS-1".parse().unwrap(),
        scope: Some("space:3".to_owned()),
        actor: ulb_core::events::Actor::Account(flagger.id),
        action: "created".to_owned(),
        source: ulb_core::events::PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        before: None,
        after: Some(json!({ "title": "Eintrag" })),
    })
    .await
    .unwrap();
    assert!(created.is_ok(), "{created:?}");
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VS-1" }))
            .await
            .0,
        201
    );
    let scoped = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq("VS") & ArtifactEvent::action.eq("v4.flagged"))
        .first()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(scoped.scope.as_deref(), Some("space:3"));

    // Without an earlier event there is no scope: only the audit keeps the step.
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VS-2" }))
            .await
            .0,
        201
    );
    let logged = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq("VS") & ArtifactEvent::artifact_number.eq(2))
        .count()
        .await
        .unwrap();
    assert_eq!(logged, 0);
    let audited = V4FlagAudit::query()
        .filter(V4FlagAudit::artifact_prefix.eq("VS"))
        .count()
        .await
        .unwrap();
    assert_eq!(audited, 2);
    assert_eq!(
        post(
            &app,
            &org.reviewer,
            "/api/v4-flags/VS-1/lower",
            json!({ "class": "V2" })
        )
        .await
        .0,
        200
    );
}

/// Nothing flagged as possibly V4 goes to a language model (#1073): the
/// agent's tool call hides it also for the reviewer, who reads it over REST.
#[laravel::test]
async fn the_agent_never_reads_a_flagged_artifact_even_for_the_reviewer(app: Application) {
    use app::bundles::ai_agent::tools::{self, Outcome};
    let org = org().await;
    let mut settings = app::bundles::ai_agent::settings::load().await.unwrap();
    settings.enabled = true;
    settings.allow_list = vec!["references.show".to_owned()];
    app::bundles::ai_agent::settings::persist(org.reviewer.id, &settings)
        .await
        .unwrap();
    let show = |reference: &'static str| {
        tools::call(
            org.reviewer.clone(),
            "references.show",
            json!({ "reference": reference }),
        )
    };
    assert!(
        matches!(show("VF-1").await.unwrap(), Outcome::Result(_)),
        "not flagged yet"
    );
    let flagger = user().await;
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-1" }))
            .await
            .0,
        201
    );

    assert_eq!(
        get(&app, &org.reviewer, "/api/references/VF-1").await.0,
        200,
        "the reviewer"
    );
    match show("VF-1").await.unwrap() {
        Outcome::Error { status, .. } => assert_eq!(status, 404, "like an unknown artifact"),
        other => panic!("the flagged artifact reached the agent: {other:?}"),
    }
    assert!(
        matches!(show("VF-2").await.unwrap(), Outcome::Result(_)),
        "the rest stays"
    );
    // The rule itself: inside a model's call nobody reviews.
    let reviewer = org.reviewer.id;
    assert!(app::v4_flags::is_reviewer(reviewer).await.unwrap());
    assert!(
        !app::v4_flags::through_model(app::v4_flags::is_reviewer(reviewer))
            .await
            .unwrap()
    );
    assert!(app::v4_flags::is_reviewer(reviewer).await.unwrap(), "only inside");
}

/// The place of a mention goes to a model only when it is not flagged: the
/// reviewer reads a flagged space and a flagged thread, the agent answers
/// in neither (#1073).
#[laravel::test]
async fn the_agent_answers_in_no_flagged_place_even_for_the_reviewer(app: Application) {
    use app::bundles::ai_agent::answer::readable_for_a_model;
    use app::bundles::ai_agent::tools::{self, Outcome};
    use ulb_bundle_ai_agent::audience::Tools;
    let org = org().await;
    let reviewer = org.reviewer.clone();
    let kind = create!(OrgUnitKind {
        key: "team",
        label: "Team",
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    let team = create!(OrgUnit {
        parent_id: Some(org.root.id),
        kind_id: kind.id,
        name: "Geheimes Team"
    })
    .await
    .unwrap();
    let space = app::spaces::create_space(team.id, "Raum", InformationClass::V2)
        .await
        .unwrap();
    let mut settings = app::bundles::ai_agent::settings::load().await.unwrap();
    settings.enabled = true;
    settings.allow_list = ["chat.timeline", "chat.threads.show", "chat.mentions.index"]
        .map(str::to_owned)
        .to_vec();
    app::bundles::ai_agent::settings::persist(reviewer.id, &settings)
        .await
        .unwrap();
    let timeline = || {
        tools::call_in(
            reviewer.clone(),
            "chat.timeline",
            json!({ "space_id": space.id }),
            Tools::OfSpace(space.id),
        )
    };
    assert!(readable_for_a_model(reviewer.id, space.id, None).await.unwrap());
    assert!(readable_for_a_model(reviewer.id, space.id, Some("VF-1")).await.unwrap());
    assert!(
        !readable_for_a_model(reviewer.id, space.id, Some("VF-999"))
            .await
            .unwrap(),
        "unknown"
    );
    assert!(
        !readable_for_a_model(reviewer.id, space.id, Some("kein artefakt"))
            .await
            .unwrap()
    );
    assert!(
        !readable_for_a_model(reviewer.id, 999_999_999, None).await.unwrap(),
        "no space"
    );
    assert!(
        matches!(timeline().await.unwrap(), Outcome::Result(_)),
        "not flagged yet"
    );
    // A thread under VF-1 and one under VF-2, written before any flag.
    let chat = format!("/api/spaces/{}/chat/messages", space.id);
    for thread in ["VF-1", "VF-2"] {
        let body = json!({ "body": format!("streng geheim {thread}"), "thread": thread });
        assert_eq!(post(&app, &reviewer, &chat, body).await.0, 201);
    }
    let thread = |artifact: &'static str| {
        tools::call(
            reviewer.clone(),
            "chat.threads.show",
            json!({ "space_id": space.id, "artifact": artifact }),
        )
    };
    let shown = format!("{:?}", timeline().await.unwrap());
    assert!(
        shown.contains("geheim VF-1") && shown.contains("geheim VF-2"),
        "{shown}"
    );
    assert!(matches!(thread("VF-1").await.unwrap(), Outcome::Result(_)));
    // A mention in each thread, from one member of the team to another.
    let (writer, mentioned) = (member_of(&team).await, member_of(&team).await);
    for thread in ["VF-1", "VF-2"] {
        let body = json!({
            "body": format!("@{} erwähnt in {thread}", mentioned.name),
            "thread": thread,
            "mentions": [mentioned.id],
        });
        assert_eq!(post(&app, &writer, &chat, body).await.0, 201);
    }
    let mentions = || tools::call(mentioned.clone(), "chat.mentions.index", json!({}));
    let listed = format!("{:?}", mentions().await.unwrap());
    assert!(listed.contains("in VF-1") && listed.contains("in VF-2"), "{listed}");
    assert!(readable_for_a_model(writer.id, space.id, None).await.unwrap());

    let flagger = user().await;
    assert_eq!(
        post(&app, &flagger, "/api/v4-flags", json!({ "reference": "VF-1" }))
            .await
            .0,
        201
    );
    assert!(
        !readable_for_a_model(reviewer.id, space.id, Some("VF-1")).await.unwrap(),
        "flagged thread"
    );
    assert!(readable_for_a_model(reviewer.id, space.id, Some("VF-2")).await.unwrap());
    assert!(
        readable_for_a_model(reviewer.id, space.id, None).await.unwrap(),
        "the chat itself"
    );
    // The chat's own reads leave the flagged thread out for a model.
    let shown = format!("{:?}", timeline().await.unwrap());
    assert!(!shown.contains("VF-1"), "{shown}");
    assert!(shown.contains("in VF-2"), "{shown}");
    match thread("VF-1").await.unwrap() {
        Outcome::Error { status, .. } => assert_eq!(status, 404),
        other => panic!("the flagged thread reached the agent: {other:?}"),
    }
    assert!(format!("{:?}", thread("VF-2").await.unwrap()).contains("geheim VF-2"));
    let listed = format!("{:?}", mentions().await.unwrap());
    assert!(!listed.contains("VF-1"), "{listed}");
    assert!(listed.contains("in VF-2"), "{listed}");
    // A person still reads the thread with its space, the mention too.
    let by_rest = get(&app, &mentioned, "/api/chat/mentions").await.1.to_string();
    assert!(by_rest.contains("in VF-1"), "{by_rest}");

    let unit = format!("ORG-{}", team.id);
    assert_eq!(
        post(&app, &writer, "/api/v4-flags", json!({ "reference": unit }))
            .await
            .0,
        201
    );
    assert_eq!(
        get(&app, &reviewer, &format!("/api/spaces/{}", space.id)).await.0,
        200,
        "the reviewer"
    );
    assert!(
        !readable_for_a_model(reviewer.id, space.id, None).await.unwrap(),
        "flagged space"
    );
    match timeline().await.unwrap() {
        Outcome::Error { status, .. } => assert_eq!(status, 404),
        other => panic!("the flagged space reached the agent: {other:?}"),
    }
}
