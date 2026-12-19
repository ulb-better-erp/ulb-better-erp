//! References and badges (#11) over REST, MCP and the page. The fixture
//! types `FX` (core) and `SW` (bundle `demo-refs`) exist only in this test
//! binary. `FX` numbers 1 to 6 exist; 7 exists but is hidden from every
//! viewer; 8 reports class V2 although the type declares V1 (a resolver
//! must not widen its type); every lookup also answers the unrequested
//! number 99. Fixture number `n` lies in space `n` (#265). The pure rules are tested in
//! `crates/core/src/reference_tests.rs`.

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind};
use app::references::{self, ArtifactType, Badge, Lookup, ReferenceLink, ResolveFuture};
use app::registry::{self, BundleEntry};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::InformationClass;
use ulb_core::registry::CORE;

const MODERN: &str = "2026-07-28";

inventory::submit! {
    ArtifactType { prefix: "FX", bundle: CORE, label: "Testartefakt", class: InformationClass::V1, resolve: fixture }
}

inventory::submit! {
    BundleEntry { key: "demo-refs", depends_on: &[], description: "Fixture of tests/references.rs" }
}

inventory::submit! {
    ArtifactType { prefix: "SW", bundle: "demo-refs", label: "Schaltbar", class: InformationClass::V2, resolve: fixture }
}

fn fixture(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let mut found: Vec<(u64, Badge)> = lookup
            .numbers
            .iter()
            .copied()
            .filter(|number| (1..=8).contains(number) && *number != 7)
            .map(|number| {
                let class = if number == 8 {
                    InformationClass::V2
                } else {
                    InformationClass::V1
                };
                (
                    number,
                    Badge {
                        title: format!("Titel {number}"),
                        summary: format!("Kurzinfo {number}, siehe FX-1"),
                        url: format!("/fixtures/{number}"),
                        class,
                        space: Some(number),
                    },
                )
            })
            .collect();
        found.push((
            99,
            Badge {
                title: "nicht gefragt".to_owned(),
                summary: String::new(),
                url: "/x".to_owned(),
                class: InformationClass::V1,
                space: None,
            },
        ));
        Ok(found)
    })
}

async fn user() -> User {
    User::factory().create().await.unwrap()
}

async fn get(app: &Application, user: &User, path: &str) -> (u16, Value) {
    let response = app.get(path).acting_as(user).header("accept", "application/json").await;
    (response.status().as_u16(), response.json())
}

fn ids(body: &Value) -> Vec<String> {
    body["badges"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|badge| badge["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn linked(body: &Value) -> Vec<String> {
    body["links"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|link| link["other"]["id"].as_str().unwrap_or_default().to_owned())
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

#[laravel::test]
async fn the_registered_types_pass_the_start_check(_app: Application) {
    assert_eq!(registry::check(), Ok(()));
    let prefixes: Vec<&str> = references::types().iter().map(|kind| kind.prefix).collect();
    // Bundles add their own types (`TK` of tickets); the list is sorted and
    // holds the core's and the fixtures' types, so no slice edits this line.
    assert!(prefixes.is_sorted(), "{prefixes:?}");
    for prefix in ["FX", "ORG", "SW"] {
        assert!(prefixes.contains(&prefix), "{prefixes:?}");
    }
}

#[laravel::test]
async fn resolve_returns_only_visible_badges_in_text_order_req_wi_03_1_30cd(app: Application) {
    let viewer = user().await;
    let (status, body) = get(&app, &viewer, "/api/references?ids=FX-3,FX-7,FX-1,XX-1,FX-9,FX-3,fx-2").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(ids(&body), ["FX-3", "FX-1"]);
    assert_eq!(
        body["badges"][0],
        json!({
            "id": "FX-3", "kind": "Testartefakt", "title": "Titel 3",
            "summary": "Kurzinfo 3, siehe FX-1", "url": "/fixtures/3", "class": "V1",
        })
    );
}

#[laravel::test]
async fn a_hidden_id_answers_exactly_like_a_missing_one_req_wi_03_1_30cd(app: Application) {
    let viewer = user().await;
    let (_, hidden) = get(&app, &viewer, "/api/references?ids=FX-7").await;
    let (_, missing) = get(&app, &viewer, "/api/references?ids=FX-9").await;
    assert_eq!(hidden, missing);
    assert_eq!(hidden, json!({ "badges": [] }));
    let (hidden_status, hidden) = get(&app, &viewer, "/api/references/FX-7").await;
    let (missing_status, missing) = get(&app, &viewer, "/api/references/FX-9").await;
    let (unknown_status, unknown) = get(&app, &viewer, "/api/references/XX-1").await;
    assert_eq!((hidden_status, missing_status, unknown_status), (404, 404, 404));
    assert_eq!(hidden, missing);
    assert_eq!(hidden, unknown);
    assert!(hidden.to_string().contains(references::NOT_FOUND), "{hidden}");
}

#[laravel::test]
async fn a_resolver_cannot_widen_the_class_of_its_type(app: Application) {
    let viewer = user().await;
    let (_, body) = get(&app, &viewer, "/api/references?ids=FX-8,FX-2").await;
    assert_eq!(ids(&body), ["FX-2"]);
}

#[laravel::test]
async fn one_request_resolves_at_most_fifty_ids(app: Application) {
    let viewer = user().await;
    let fifty: Vec<String> = (1..=50).map(|number| format!("FX-{number}")).collect();
    let (status, body) = get(&app, &viewer, &format!("/api/references?ids={}", fifty.join(","))).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(ids(&body).len(), 6, "FX-1 to FX-6; 7 is hidden, 8 too high: {body}");
    let repeated = format!("{},FX-1,FX-50", fifty.join(","));
    assert_eq!(
        get(&app, &viewer, &format!("/api/references?ids={repeated}")).await.0,
        200
    );
    let (status, body) = get(&app, &viewer, &format!("/api/references?ids={},FX-51", fifty.join(","))).await;
    assert_eq!(status, 422);
    assert!(body.to_string().contains("at most 50"), "{body}");
}

#[laravel::test]
async fn a_switched_off_bundle_resolves_no_badge(app: Application) {
    let viewer = user().await;
    let (_, body) = get(&app, &viewer, "/api/references?ids=SW-1,FX-1").await;
    assert_eq!(ids(&body), ["SW-1", "FX-1"]);
    registry::set_switch("demo-refs", 0, false).await.unwrap();
    let (_, body) = get(&app, &viewer, "/api/references?ids=SW-1,FX-1").await;
    assert_eq!(ids(&body), ["FX-1"]);
    assert_eq!(get(&app, &viewer, "/api/references/SW-1").await.0, 404);
}

#[laravel::test]
async fn a_bundle_switched_off_in_a_space_resolves_no_badge_there_on_any_door(app: Application) {
    // #265: the space switch is applied by `references::resolve` for every
    // artifact type, so no bundle resolver can forget it.
    let viewer = user().await;
    create!(ReferenceLink {
        a_prefix: "FX",
        a_number: 1_u64,
        b_prefix: "SW",
        b_number: 2_u64,
        created_by: Option::<u64>::None,
    })
    .await
    .unwrap();
    registry::set_switch("demo-refs", 2, false).await.unwrap();
    let (_, body) = get(&app, &viewer, "/api/references?ids=SW-1,SW-2,FX-2").await;
    assert_eq!(ids(&body), ["SW-1", "FX-2"]);
    assert_eq!(get(&app, &viewer, "/api/references/SW-2").await.0, 404);
    let result = mcp_tool(&app, &viewer, "references.resolve", json!({ "ids": "SW-1 SW-2" })).await;
    assert_eq!(ids(&result["structuredContent"]), ["SW-1"]);
    let (_, one) = get(&app, &viewer, "/api/references/FX-1").await;
    assert_eq!(linked(&one), [] as [&str; 0]);
    let response = app
        .post("/api/references/FX-3/links")
        .acting_as(&viewer)
        .json(json!({ "to": "SW-2" }))
        .await;
    assert_eq!(response.status().as_u16(), 404);

    registry::set_switch("demo-refs", 2, true).await.unwrap();
    let (_, body) = get(&app, &viewer, "/api/references?ids=SW-1,SW-2,FX-2").await;
    assert_eq!(ids(&body), ["SW-1", "SW-2", "FX-2"]);
    let (_, one) = get(&app, &viewer, "/api/references/FX-1").await;
    assert_eq!(linked(&one), ["SW-2"]);
}

#[laravel::test]
async fn the_core_ignores_space_switches(app: Application) {
    let viewer = user().await;
    registry::set_switch(CORE, 3, false).await.unwrap();
    let (_, body) = get(&app, &viewer, "/api/references?ids=FX-3").await;
    assert_eq!(ids(&body), ["FX-3"]);
}

#[laravel::test]
async fn a_link_is_stored_once_and_shown_on_both_sides_req_ux_05_1_59b2(app: Application) {
    let viewer = user().await;
    let response = app
        .post("/api/references/FX-2/links")
        .acting_as(&viewer)
        .json(json!({ "to": "FX-1" }))
        .await;
    assert_eq!(response.status().as_u16(), 201);
    assert_eq!(response.json()["link"]["other"]["id"], "FX-1");

    let (_, two) = get(&app, &viewer, "/api/references/FX-2").await;
    let (_, one) = get(&app, &viewer, "/api/references/FX-1").await;
    assert_eq!(two["badge"]["id"], "FX-2");
    assert_eq!(linked(&two), ["FX-1"]);
    assert_eq!(linked(&one), ["FX-2"]);

    let rows = ReferenceLink::all().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].a_prefix.as_str(),
            rows[0].a_number,
            rows[0].b_number,
            rows[0].created_by
        ),
        ("FX", 1, 2, Some(viewer.id))
    );

    for (from, to) in [("FX-2", "FX-1"), ("FX-1", "FX-2")] {
        let response = app
            .post(format!("/api/references/{from}/links"))
            .acting_as(&viewer)
            .json(json!({ "to": to }))
            .await;
        assert_eq!(response.status().as_u16(), 422, "{from} -> {to}");
        assert!(response.text().contains("linked already"));
    }
    let response = app
        .post("/api/references/FX-1/links")
        .acting_as(&viewer)
        .json(json!({ "to": "FX-1" }))
        .await;
    assert_eq!(response.status().as_u16(), 422);
    assert!(response.text().contains("itself"));
}

#[laravel::test]
async fn links_sort_by_the_other_end(app: Application) {
    let viewer = user().await;
    for to in ["FX-5", "ORG-1", "FX-3"] {
        let _ = app
            .post("/api/references/FX-4/links")
            .acting_as(&viewer)
            .json(json!({ "to": to }))
            .await;
    }
    let (_, body) = get(&app, &viewer, "/api/references/FX-4").await;
    assert_eq!(linked(&body), ["FX-3", "FX-5"], "ORG-1 does not exist here");
}

#[laravel::test]
async fn a_hidden_end_cannot_be_linked_and_its_links_leave_no_trace(app: Application) {
    let viewer = user().await;
    let mut answers = Vec::new();
    for (from, to) in [("FX-1", "FX-7"), ("FX-1", "FX-9"), ("FX-7", "FX-1"), ("FX-1", "bad")] {
        let response = app
            .post(format!("/api/references/{from}/links"))
            .acting_as(&viewer)
            .json(json!({ "to": to }))
            .await;
        answers.push((response.status().as_u16(), response.text()));
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]), "{answers:?}");
    assert_eq!(answers[0].0, 404);
    assert!(ReferenceLink::all().await.unwrap().is_empty());

    // A link stored while the end was visible: the end is now hidden.
    create!(ReferenceLink {
        a_prefix: "FX",
        a_number: 1_u64,
        b_prefix: "FX",
        b_number: 7_u64,
        created_by: Option::<u64>::None,
    })
    .await
    .unwrap();
    let (status, body) = get(&app, &viewer, "/api/references/FX-1").await;
    assert_eq!(status, 200);
    assert_eq!(linked(&body), [] as [&str; 0]);
    assert!(!body.to_string().contains("FX-7"), "{body}");
    let response = app.delete("/api/references/FX-1/links/FX-7").acting_as(&viewer).await;
    assert_eq!(response.status().as_u16(), 404);
    assert_eq!(ReferenceLink::all().await.unwrap().len(), 1);
}

#[laravel::test]
async fn a_link_is_removed_from_either_side_once(app: Application) {
    let viewer = user().await;
    let _ = app
        .post("/api/references/FX-1/links")
        .acting_as(&viewer)
        .json(json!({ "to": "FX-2" }))
        .await;
    let response = app.delete("/api/references/FX-2/links/FX-1").acting_as(&viewer).await;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.json(), json!({ "deleted": true }));
    assert!(ReferenceLink::all().await.unwrap().is_empty());
    let response = app.delete("/api/references/FX-2/links/FX-1").acting_as(&viewer).await;
    assert_eq!(response.status().as_u16(), 404);
    let response = app.delete("/api/references/FX-2/links/FX-2").acting_as(&viewer).await;
    assert_eq!(response.status().as_u16(), 404);
}

#[laravel::test]
async fn mcp_gives_the_same_answers_as_rest(app: Application) {
    let viewer = user().await;
    let result = mcp_tool(
        &app,
        &viewer,
        "references.links.store",
        json!({ "reference": "FX-1", "to": "FX-2" }),
    )
    .await;
    assert_eq!(result["structuredContent"]["link"]["other"]["id"], "FX-2");
    let result = mcp_tool(&app, &viewer, "references.show", json!({ "reference": "FX-2" })).await;
    let (_, rest) = get(&app, &viewer, "/api/references/FX-2").await;
    assert_eq!(result["structuredContent"], rest);
    let result = mcp_tool(&app, &viewer, "references.resolve", json!({ "ids": "FX-1 FX-7" })).await;
    let (_, rest) = get(&app, &viewer, "/api/references?ids=FX-1%20FX-7").await;
    assert_eq!(result["structuredContent"], rest);
    let result = mcp_tool(&app, &viewer, "references.show", json!({ "reference": "FX-7" })).await;
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"]["status"], 404);
    let result = mcp_tool(
        &app,
        &viewer,
        "references.links.destroy",
        json!({ "reference": "FX-1", "to": "FX-2" }),
    )
    .await;
    assert_eq!(result["structuredContent"], json!({ "deleted": true }));
}

/// The status and body of a REST call, and of the MCP tool with the same input.
async fn both_doors(app: &Application, user: &User, name: &str, input: Value) -> ((u16, Value), (u16, Value)) {
    let reference = input["reference"].as_str().unwrap_or_default().to_owned();
    let to = input["to"].as_str().unwrap_or_default().to_owned();
    let response = if name == "references.links.store" {
        app.post(format!("/api/references/{reference}/links"))
            .acting_as(user)
            .json(json!({ "to": to }))
            .await
    } else {
        app.delete(format!("/api/references/{reference}/links/{to}"))
            .acting_as(user)
            .header("accept", "application/json")
            .await
    };
    let rest = (response.status().as_u16(), response.json());
    let result = mcp_tool(app, user, name, input).await;
    let content = result["structuredContent"].clone();
    let status = if result["isError"] == true {
        u16::try_from(content["status"].as_u64().unwrap_or_default()).unwrap_or_default()
    } else if name == "references.links.store" {
        201
    } else {
        200
    };
    (rest, (status, content))
}

#[laravel::test]
async fn link_commands_refuse_alike_on_both_doors(app: Application) {
    let viewer = user().await;
    let _ = app
        .post("/api/references/FX-1/links")
        .acting_as(&viewer)
        .json(json!({ "to": "FX-2" }))
        .await;
    let cases = [
        (
            "references.links.store",
            json!({ "reference": "FX-1", "to": "FX-2" }),
            422,
        ),
        (
            "references.links.store",
            json!({ "reference": "FX-1", "to": "FX-1" }),
            422,
        ),
        (
            "references.links.store",
            json!({ "reference": "FX-1", "to": "FX-7" }),
            404,
        ),
        (
            "references.links.destroy",
            json!({ "reference": "FX-1", "to": "FX-3" }),
            404,
        ),
        (
            "references.links.destroy",
            json!({ "reference": "FX-7", "to": "FX-1" }),
            404,
        ),
    ];
    for (name, input, status) in cases {
        let ((rest_status, rest), (mcp_status, mcp)) = both_doors(&app, &viewer, name, input.clone()).await;
        assert_eq!(
            (rest_status, mcp_status),
            (status, status),
            "{name} {input}: REST {rest} MCP {mcp}"
        );
        let message = rest["message"].as_str().unwrap_or_default();
        assert!(
            !message.is_empty() && mcp.to_string().contains(message),
            "{name} {input}: REST {rest} MCP {mcp}"
        );
    }
    let ((rest_status, _), _) = both_doors(
        &app,
        &viewer,
        "references.links.destroy",
        json!({ "reference": "FX-2", "to": "FX-1" }),
    )
    .await;
    assert_eq!(rest_status, 200);
}

#[laravel::test]
async fn a_bare_number_is_no_id(app: Application) {
    let viewer = user().await;
    assert_eq!(get(&app, &viewer, "/api/references/5").await.0, 404);
    let (status, body) = get(&app, &viewer, "/api/references?ids=5").await;
    assert_eq!((status, body), (200, json!({ "badges": [] })));
}

#[laravel::test]
async fn guests_get_nothing(app: Application) {
    let response = app
        .get("/api/references?ids=FX-1")
        .header("accept", "application/json")
        .await;
    assert_eq!(response.status().as_u16(), 401);
    let response = app.get("/references/FX-1").await;
    assert!(response.status().is_redirection(), "{}", response.status());
}

async fn organisation() -> (OrgUnit, OrgUnit) {
    let kind = create!(OrgUnitKind {
        key: "institute",
        label: "Institut",
        isolated: true,
        owns_services: false
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: Option::<u64>::None,
        kind_id: kind.id,
        name: "Bibliothek"
    })
    .await
    .unwrap();
    let child = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind.id,
        name: "Institut A"
    })
    .await
    .unwrap();
    (root, child)
}

#[laravel::test]
async fn organisation_units_are_artifacts_for_every_signed_in_account(app: Application) {
    let (root, child) = organisation().await;
    let viewer = user().await;
    let (_, body) = get(
        &app,
        &viewer,
        &format!("/api/references?ids=ORG-{},ORG-{}", child.id, root.id),
    )
    .await;
    assert_eq!(
        body["badges"],
        json!([
            {
                "id": format!("ORG-{}", child.id), "kind": "Organisationseinheit", "title": "Institut A",
                "summary": format!("Institut, gehört zu ORG-{}", root.id),
                "url": format!("/references/ORG-{}", child.id), "class": "V2",
            },
            {
                "id": format!("ORG-{}", root.id), "kind": "Organisationseinheit", "title": "Bibliothek",
                "summary": "Institut, oberste Einheit",
                "url": format!("/references/ORG-{}", root.id), "class": "V2",
            },
        ])
    );
    let (_, body) = get(&app, &viewer, &format!("/api/references?ids=ORG-{}", child.id + 100)).await;
    assert_eq!(body, json!({ "badges": [] }));
}

#[laravel::test]
async fn the_page_shows_the_badge_and_the_links(app: Application) {
    let viewer = user().await;
    let _ = app
        .post("/api/references/FX-1/links")
        .acting_as(&viewer)
        .json(json!({ "to": "FX-2" }))
        .await;
    app.get("/references/FX-2")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("references/Show")
        .equals("badge.id", "FX-2")
        .equals("badge.summary", "Kurzinfo 2, siehe FX-1")
        .equals("links.0.other.id", "FX-1")
        .has_count("links", 1)
        // An artifact in a space: the chat column shows its thread there (CHT-04).
        .equals("chat.space_id", 2)
        .equals("chat.thread", "FX-2");
    app.get("/references/FX-7").acting_as(&viewer).await.assert_status(404);
    app.get("/references/nonsense")
        .acting_as(&viewer)
        .await
        .assert_status(404);
}

#[laravel::test]
async fn the_page_form_links_and_reports_refusals_in_german_req_ux_04_1_d716(app: Application) {
    let viewer = user().await;
    app.post("/references/FX-1/links")
        .acting_as(&viewer)
        .from("/references/FX-1")
        .form([("to", " FX-3 ")])
        .await
        .assert_redirect_to("/references/FX-1");
    assert_eq!(ReferenceLink::all().await.unwrap().len(), 1);
    for (to, message) in [
        ("FX-7", "Kein sichtbarer Eintrag mit dieser Nummer."),
        ("FX-1", "Ein Eintrag kann nicht mit sich selbst verknüpft werden."),
        ("FX-3", "Diese Einträge sind schon verknüpft."),
    ] {
        app.post("/references/FX-1/links")
            .acting_as(&viewer)
            .from("/references/FX-1")
            .form([("to", to)])
            .await
            .assert_redirect_back_with_errors(&["to"])
            .assert_invalid_messages(&[("to", message)]);
    }
    app.post("/references/FX-7/links")
        .acting_as(&viewer)
        .form([("to", "FX-1")])
        .await
        .assert_status(404);
    app.delete("/references/FX-3/links/FX-1")
        .acting_as(&viewer)
        .from("/references/FX-3")
        .await
        .assert_redirect_to("/references/FX-3");
    assert!(ReferenceLink::all().await.unwrap().is_empty());
}

#[laravel::test]
async fn the_form_refuses_a_longer_text_than_the_longest_id(app: Application) {
    let viewer = user().await;
    let longest = "ABCDEF-123456789012345";
    assert_eq!(longest.len(), ulb_core::reference::MAX_ID_LEN);
    app.post("/references/FX-1/links")
        .acting_as(&viewer)
        .from("/references/FX-1")
        .form([("to", longest)])
        .await
        .assert_redirect_back_with_errors(&["to"])
        .assert_invalid_messages(&[("to", "Kein sichtbarer Eintrag mit dieser Nummer.")]);
    app.post("/references/FX-1/links")
        .acting_as(&viewer)
        .from("/references/FX-1")
        .form([("to", format!("{longest}1").as_str())])
        .await
        .assert_redirect_back_with_errors(&["to"]);
    assert!(ReferenceLink::all().await.unwrap().is_empty());
}

#[laravel::test]
async fn the_links_of_an_id_are_exactly_those_with_it_at_an_end(_app: Application) {
    // Ends that share a prefix or a number with others, on both sides.
    let pairs = [
        (("FX", 1), ("FX", 2)),
        (("FX", 2), ("SW", 1)),
        (("FX", 3), ("SW", 2)),
        (("SW", 1), ("SW", 3)),
        (("FX", 4), ("SW", 4)),
    ];
    for ((a_prefix, a_number), (b_prefix, b_number)) in pairs {
        create!(ReferenceLink {
            a_prefix: a_prefix,
            a_number: a_number,
            b_prefix: b_prefix,
            b_number: b_number,
            created_by: None::<u64>,
        })
        .await
        .unwrap();
    }
    for prefix in ["FX", "SW"] {
        for number in 1..=5_u64 {
            let me = ulb_core::reference::RefId::new(prefix, number).unwrap();
            let mut found: Vec<((String, u64), (String, u64))> = app::testing::links_touching(&me)
                .await
                .unwrap()
                .into_iter()
                .map(|row| ((row.a_prefix, row.a_number), (row.b_prefix, row.b_number)))
                .collect();
            found.sort();
            let mut expected: Vec<((String, u64), (String, u64))> = pairs
                .iter()
                .filter(|(a, b)| *a == (prefix, number) || *b == (prefix, number))
                .map(|((ap, an), (bp, bn))| (((*ap).to_owned(), *an), ((*bp).to_owned(), *bn)))
                .collect();
            expected.sort();
            assert_eq!(found, expected, "{prefix}-{number}");
        }
    }
}
