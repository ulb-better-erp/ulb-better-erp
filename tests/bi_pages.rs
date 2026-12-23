//! The pages of bi-platform (#414, BI-07, BI-12): a dashboard draws each
//! tile from its query through the same gate as the commands, the builder
//! works without any LLM provider.

mod bi_fixture;
mod doors;

use app::bundles::bi_platform::dashboards::EDIT;
use app::bundles::bi_platform::llm::MANAGE_LLM;
use app::models::User;
use bi_fixture::{command, dataset, gold_table, org, person, service};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::zone::data_access::READ_V2;

struct Board {
    space: app::spaces::Space,
    root: app::org::OrgUnit,
    editor: User,
    reader: User,
    member: User,
    stranger: User,
}

async fn board() -> Board {
    let org = org().await;
    let [a, b] = &org.teams;
    service("component:default/opac", "V2", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    gold_table().await;
    let space = create!(app::spaces::Space {
        team_id: a.id,
        name: "Katalog",
        class: "V2"
    })
    .await
    .unwrap();
    Board {
        space,
        root: org.root.clone(),
        editor: person(a, &[EDIT, READ_V2], a, &org.root).await,
        reader: person(a, &[READ_V2], a, &org.root).await,
        member: person(a, &[], a, &org.root).await,
        stranger: person(b, &[READ_V2], b, &org.root).await,
    }
}

fn spec() -> Value {
    json!({
        "spec": "ulb-dashboard/1",
        "title": "Tickets je Kanal",
        "filters": [{ "dimension": "opac_tickets_per_day.channel", "default": null }],
        "tiles": [
            { "id": "t1", "title": "Je Kanal",
              "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"] },
              "chart": { "kind": "bar", "x": "channel", "y": "tickets" } },
            { "id": "t2", "title": "Summe",
              "query": { "model": "opac_tickets_per_day", "measures": ["tickets"] },
              "chart": { "kind": "kpi", "y": "tickets" } }
        ]
    })
}

async fn dashboard(app: &Application, board: &Board) -> u64 {
    let input = json!({ "space_id": board.space.id, "spec": spec(), "origin": "builder" });
    let (status, body) = doors::rest(app, &board.editor, command("bi_platform.dashboards.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

fn channels(tiles: &Value) -> Vec<String> {
    tiles[0]["answer"]["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["channel"].as_str().map(str::to_owned))
        .collect()
}

#[laravel::test]
async fn a_dashboard_page_draws_each_tile_from_its_query_req_bi_07_2_acf4(app: Application) {
    let board = board().await;
    let id = dashboard(&app, &board).await;
    let response = app.get(format!("/bi/dashboards/{id}")).acting_as(&board.reader).await;
    let page = response.assert_ok().assert_inertia();
    let page = page.component("bi/Show");
    let tiles = page.prop("tiles").cloned().unwrap_or_default();
    assert_eq!(channels(&tiles), ["mail", "portal"], "{tiles}");
    assert_eq!(tiles[1]["answer"]["rows"][0]["tickets"], json!(820), "{tiles}");
    assert_eq!(
        page.prop("dashboard").map(|d| d["may_edit"].clone()),
        Some(json!(false))
    );

    let response = app
        .get(format!(
            "/bi/dashboards/{id}?opac_tickets_per_day.channel=mail&other.x=1"
        ))
        .acting_as(&board.reader)
        .await;
    let page = response.assert_ok().assert_inertia();
    let tiles = page.prop("tiles").cloned().unwrap_or_default();
    assert_eq!(channels(&tiles), ["mail"], "the filter narrows the tiles of its model");
    assert_eq!(tiles[1]["answer"]["rows"][0]["tickets"], json!(15), "{tiles}");
    assert_eq!(
        page.prop("chosen"),
        Some(&json!({ "opac_tickets_per_day.channel": "mail" }))
    );
}

/// The pages read through the same gate as the commands: who may not see
/// the data or the space gets `404`, who may not edit gets no builder.
#[laravel::test]
async fn a_page_shows_nothing_a_command_would_refuse(app: Application) {
    let board = board().await;
    let id = dashboard(&app, &board).await;
    for user in [&board.member, &board.stranger] {
        app.get(format!("/bi/dashboards/{id}"))
            .acting_as(user)
            .await
            .assert_not_found();
        let page = app.get("/bi").acting_as(user).await.assert_ok().assert_inertia();
        assert_eq!(page.prop("dashboards"), Some(&json!([])));
        let (status, _) = doors::rest(
            &app,
            user,
            command("bi_platform.dashboards.show"),
            &json!({ "dashboard_id": id }),
        )
        .await;
        assert_eq!(status, 404);
    }
    app.get(format!("/bi/builder?dashboard={id}"))
        .acting_as(&board.reader)
        .await
        .assert_forbidden();
    app.get("/bi/builder").acting_as(&board.reader).await.assert_forbidden();
    app.get("/bi/dashboards/abc")
        .acting_as(&board.reader)
        .await
        .assert_not_found();
}

/// BI-12: the manual builder needs no LLM provider; it offers the models
/// the person may see (semantic layer only, BI-09) and the spaces they may
/// create dashboards in.
#[laravel::test]
async fn the_builder_works_without_any_llm_provider_req_bi_09_2_b5d8(app: Application) {
    let board = board().await;
    let (_, providers) = doors::rest(
        &app,
        &board.editor,
        command("bi_platform.llm.providers.index"),
        &json!({}),
    )
    .await;
    assert!(
        providers.as_array().is_none_or(Vec::is_empty),
        "no provider: {providers}"
    );
    let response = app
        .get(format!("/bi/builder?space={}", board.space.id))
        .acting_as(&board.editor)
        .await;
    let page = response.assert_ok().assert_inertia();
    let page = page.component("bi/Builder");
    let models: Vec<Value> = page
        .prop("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        models.iter().map(|model| model["name"].clone()).collect::<Vec<_>>(),
        [json!("opac_tickets_per_day")]
    );
    for key in ["table", "schema", "column", "sql"] {
        assert!(
            !models[0].to_string().contains(&format!("\"{key}\"")),
            "the builder sees `{key}`: {}",
            models[0]
        );
    }
    assert_eq!(
        page.prop("editableSpaces"),
        Some(&json!([{ "id": board.space.id, "name": "Katalog" }]))
    );
    assert_eq!(page.prop("chat"), Some(&json!(false)), "no provider, no chat to offer");
    let admin = person(&board.root, &[MANAGE_LLM], &board.root, &board.root).await;
    let key = std::env::temp_dir().join(format!("llm-pages-key-{}", std::process::id()));
    std::fs::write(&key, "sk-pages-test").unwrap();
    let provider = json!({
        "name": "intern", "base_url": "https://llm.example.org/v1", "models": ["klein"], "default_model": "klein",
        "key_file": key.to_string_lossy(), "daily_tokens_per_person": 1000, "monthly_tokens": 10_000, "is_default": true,
    });
    let (status, body) = doors::rest(&app, &admin, command("bi_platform.llm.providers.save"), &provider).await;
    assert_eq!(status, 200, "{body}");
    let page = app
        .get(format!("/bi/builder?space={}", board.space.id))
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(
        page.prop("chat"),
        Some(&json!(true)),
        "a default provider: the chat is offered"
    );
    let id = dashboard(&app, &board).await;
    let page = app
        .get(format!("/bi/builder?dashboard={id}"))
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(page.prop("dashboard").map(|d| d["spec"].clone()), Some(spec()));
    let index = app
        .get("/bi")
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(
        index.prop("dashboards").map(|list| list[0]["id"].clone()),
        Some(json!(id))
    );
}

/// A space where bi-platform is switched off: the pages offer and show
/// nothing there that the commands refuse (a command answers 403, a view
/// 404 like a missing page).
#[laravel::test]
async fn a_switched_off_space_is_left_out_like_the_commands_do(app: Application) {
    let board = board().await;
    let id = dashboard(&app, &board).await;
    app::registry::set_switch("bi-platform", board.space.id, false)
        .await
        .unwrap();
    let (status, _) = doors::rest(
        &app,
        &board.editor,
        command("bi_platform.dashboards.show"),
        &json!({ "dashboard_id": id }),
    )
    .await;
    assert_eq!(status, 403, "the command refuses it");
    app.get(format!("/bi/builder?dashboard={id}"))
        .acting_as(&board.editor)
        .await
        .assert_status(404);
    app.get(format!("/bi/dashboards/{id}"))
        .acting_as(&board.editor)
        .await
        .assert_status(404);
    app.get(format!("/bi/builder?copy={id}"))
        .acting_as(&board.editor)
        .await
        .assert_status(404);
    let index = app
        .get("/bi")
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(index.prop("dashboards"), Some(&json!([])));
    assert_eq!(index.prop("editableSpaces"), Some(&json!([])));
    app.get(format!("/bi/builder?space={}", board.space.id))
        .acting_as(&board.editor)
        .await
        .assert_status(403);
    app::registry::set_switch("bi-platform", board.space.id, true)
        .await
        .unwrap();
    let page = app
        .get("/bi/builder?space=999999")
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(
        page.prop("space"),
        Some(&Value::Null),
        "a space it does not offer is not chosen"
    );
    let page = app
        .get(format!("/bi/builder?space={}", board.space.id))
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(page.prop("space"), Some(&json!(board.space.id)));
}
