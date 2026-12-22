//! MCP clients with a model (CLS-03.4 to CLS-03.8, #708): a person
//! registers a client for a listed model and gets its token once; the
//! token works at the MCP door only, with the person's rights, up to the
//! lower of the model's and the door's clearance; an artefact the person
//! reads but the model may not get answers its reference, title and class
//! with "nicht freigegeben für dieses Modell". Any other bearer token is
//! refused.

mod bi_fixture;
mod doors;

use app::models::User;
use app::org::OrgUnit;
use app::spaces::Space;
use bi_fixture::{command, org, person};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

const NOT_CLEARED: &str = "nicht freigegeben für dieses Modell";

struct Setup {
    /// Edits requirements in team a's space.
    lead: User,
    /// The lead of an isolated institute; nobody else sees its space.
    stranger: User,
    clearers: [User; 2],
    space: Space,
    other_space: Space,
}

async fn lead_of(team: &OrgUnit) -> User {
    let lead = User::factory().create().await.unwrap();
    create!(app::org::OrgUnitMember {
        org_unit_id: team.id,
        user_id: lead.id
    })
    .await
    .unwrap();
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    lead
}

async fn space(team: &OrgUnit, name: &str) -> Space {
    create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await
    .unwrap()
}

/// Two teams with a space each and a lead each; the model `claude` listed.
async fn setup(app: &Application) -> Setup {
    let org = org().await;
    let [a, _] = &org.teams;
    let kind = create!(app::org::OrgUnitKind {
        key: "institute",
        label: "Institut",
        isolated: true,
        owns_services: false
    })
    .await
    .unwrap();
    let institute = create!(OrgUnit {
        parent_id: Some(org.root.id),
        kind_id: kind.id,
        name: "Institut"
    })
    .await
    .unwrap();
    let setup = Setup {
        lead: lead_of(a).await,
        stranger: lead_of(&institute).await,
        clearers: [
            person(&org.root, &[CONNECTIONS_CLEAR], &org.root, &org.root).await,
            person(&org.root, &[CONNECTIONS_CLEAR], &org.root, &org.root).await,
        ],
        space: space(a, "Discovery").await,
        other_space: space(&institute, "Ausleihe").await,
    };
    let (status, body) = doors::rest(
        app,
        &setup.clearers[0],
        command("data_access.ai_client_models.add"),
        &json!({ "model": "claude" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["models"], json!(["claude"]));
    setup
}

/// Two holders of the key clear `kind` for `class`.
async fn clear(app: &Application, setup: &Setup, kind: &str, class: &str) {
    let input = json!({ "kind": kind, "class": class });
    for clearer in &setup.clearers {
        let (status, body) = doors::rest(app, clearer, command("data_access.connections.clear"), &input).await;
        assert_eq!(status, 200, "{body}");
    }
}

/// `user` registers a client for `model`; answers its token.
async fn register(app: &Application, user: &User, model: &str) -> String {
    let input = json!({ "name": "Laptop", "model": model });
    let (status, body) = doors::rest(app, user, command("data_access.ai_clients.create"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["token"].as_str().unwrap().to_owned()
}

/// A requirement of `user` in `space` with `title`, at the default V2.
async fn requirement(app: &Application, user: &User, space: &Space, title: &str) -> u64 {
    let input = json!({
        "space_id": space.id,
        "title": title,
        "sections": [{ "key": "1", "heading": "Ziel", "text": "Geheimer Inhalt." }],
    });
    let (status, body) = doors::rest(app, user, command("requirements.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["class"]["class"], "V2", "{body}");
    body["id"].as_u64().unwrap()
}

/// A tool call with `token` as bearer: the HTTP status and the body.
async fn with_token(app: &Application, token: &str, name: &str, input: &Value) -> (u16, Value) {
    with_authorization(app, &format!("Bearer {token}"), name, input).await
}

/// A tool call with the header `authorization` as given.
async fn with_authorization(app: &Application, authorization: &str, name: &str, input: &Value) -> (u16, Value) {
    let params = json!({ "name": name, "arguments": input });
    let response = app
        .post("/mcp")
        .header("authorization", authorization)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", doors::MODERN)
        .header("mcp-method", "tools/call")
        .header("mcp-name", name)
        .json(doors::mcp_request(1, "tools/call", params))
        .await;
    let status = response.status().as_u16();
    if status != 200 {
        return (status, Value::Null);
    }
    let body: Value = response.json();
    let result = &body["result"];
    if result["isError"] == true {
        let status = result["structuredContent"]["status"].as_u64().unwrap_or_default();
        return (u16::try_from(status).unwrap(), result["structuredContent"].clone());
    }
    (200, result["structuredContent"].clone())
}

fn titles(list: &Value) -> Vec<&str> {
    let mut titles: Vec<&str> = list["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["title"].as_str().unwrap())
        .collect();
    titles.sort_unstable();
    titles
}

/// The logged client calls: (client set, kind, context, outcome, command).
async fn logged() -> Vec<(bool, String, String, String, String)> {
    laravel::db::query!(
        "SELECT client_id IS NOT NULL, kind, context_class, outcome, COALESCE(command, '') FROM ai_calls ORDER BY id"
    )
    .select_as()
    .await
    .unwrap()
}

#[laravel::test]
async fn a_person_registers_a_client_for_a_listed_model_and_revokes_it_req_cls_03_4_f4a6(app: Application) {
    let setup = setup(&app).await;
    let input = json!({ "name": "Laptop", "model": "gpt" });
    let (status, body) = doors::rest(&app, &setup.lead, command("data_access.ai_clients.create"), &input).await;
    assert_eq!(status, 422, "a model the admin did not list: {body}");
    let (status, body) = doors::rest(
        &app,
        &setup.lead,
        command("data_access.ai_client_models.add"),
        &json!({ "model": "gpt" }),
    )
    .await;
    assert_eq!(status, 403, "only the clearing key lists models: {body}");

    for (name, why) in [
        ("   ", "a blank name"),
        ("", "an empty name"),
        (&*"x".repeat(81), "a name too long"),
    ] {
        let input = json!({ "name": name, "model": "claude" });
        let (status, body) = doors::rest(&app, &setup.lead, command("data_access.ai_clients.create"), &input).await;
        assert_eq!(status, 422, "{why}: {body}");
    }
    let long = json!({ "name": "x".repeat(80), "model": "claude" });
    let (status, body) = doors::rest(&app, &setup.stranger, command("data_access.ai_clients.create"), &long).await;
    assert_eq!(status, 201, "80 characters are fine: {body}");
    for model in ["client", "Claude", "x y"] {
        let (status, body) = doors::rest(
            &app,
            &setup.clearers[0],
            command("data_access.ai_client_models.add"),
            &json!({ "model": model }),
        )
        .await;
        assert_eq!(status, 422, "{model}: {body}");
    }
    let token = register(&app, &setup.lead, "claude").await;
    assert!(token.starts_with("ulbmcp_"), "{token}");
    let (status, list) = doors::rest(&app, &setup.lead, command("data_access.ai_clients.index"), &json!({})).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["models"], json!(["claude"]));
    let clients = list["clients"].as_array().unwrap();
    assert_eq!(clients.len(), 1, "{list}");
    assert_eq!(clients[0]["name"], "Laptop");
    assert_eq!(clients[0]["model"], "claude");
    assert_eq!(clients[0]["cleared_up_to"], "V1", "a new model kind starts at V1");
    assert_eq!(clients[0]["revoked"], false);
    assert!(
        !list.to_string().contains(&token[7..]),
        "the token is shown once: {list}"
    );
    let (_, theirs) = doors::rest(
        &app,
        &setup.stranger,
        command("data_access.ai_clients.index"),
        &json!({}),
    )
    .await;
    assert_eq!(
        theirs["clients"].as_array().unwrap().len(),
        1,
        "only their own: {theirs}"
    );
    assert!(
        !theirs.to_string().contains("Laptop"),
        "another's clients are not listed: {theirs}"
    );
    let (status, body) = with_token(&app, &token, "data_access.ai_clients.index", &json!({})).await;
    assert_eq!(status, 403, "a V1 model gets no intranet answer: {body}");
    clear(&app, &setup, "mcp-claude", "V2").await;

    let (status, _) = with_token(&app, &token, "data_access.ai_clients.index", &json!({})).await;
    assert_eq!(status, 200, "the token works at the MCP door");
    let (status, body) = with_token(&app, &token, "data_access.ai_clients.create", &input).await;
    assert_eq!(status, 403, "a client registers no clients: {body}");

    let id = json!({ "id": clients[0]["id"] });
    let (status, body) = doors::rest(&app, &setup.stranger, command("data_access.ai_clients.revoke"), &id).await;
    assert_eq!(status, 404, "nobody revokes another's client: {body}");
    assert_eq!(
        with_token(&app, &token, "data_access.ai_clients.index", &json!({}))
            .await
            .0,
        200
    );
    let (status, body) = doors::rest(&app, &setup.lead, command("data_access.ai_clients.revoke"), &id).await;
    assert_eq!(status, 200, "{body}");
    let (status, _) = with_token(&app, &token, "data_access.ai_clients.index", &json!({})).await;
    assert_eq!(status, 401, "a revoked token stops working");
    let (_, list) = doors::rest(&app, &setup.lead, command("data_access.ai_clients.index"), &json!({})).await;
    assert_eq!(list["clients"][0]["revoked"], true, "{list}");

    let token = register(&app, &setup.lead, "claude").await;
    assert_eq!(
        with_token(&app, &token, "data_access.ai_clients.index", &json!({}))
            .await
            .0,
        200
    );
    let stranger_token = register(&app, &setup.stranger, "claude").await;
    let id = setup.stranger.id;
    laravel::db::query!("UPDATE users SET disabled_at = now() WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let (status, _) = with_token(&app, &stranger_token, "data_access.ai_clients.index", &json!({})).await;
    assert_eq!(status, 401, "a disabled person's token stops working");
    let (status, body) = doors::rest(
        &app,
        &setup.clearers[1],
        command("data_access.ai_client_models.remove"),
        &json!({ "model": "claude" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (status, _) = with_token(&app, &token, "data_access.ai_clients.index", &json!({})).await;
    assert_eq!(status, 401, "a model taken off the list stops its clients");
}

#[laravel::test]
async fn a_client_call_is_answered_up_to_the_lower_of_model_and_door_req_cls_03_5_12cc(app: Application) {
    let setup = setup(&app).await;
    let internal = requirement(&app, &setup.lead, &setup.space, "Intern").await;
    let show = json!({ "requirement_id": internal });
    let token = register(&app, &setup.lead, "claude").await;

    // Cleared for V1, the model gets no intranet answer, list or artefact,
    // however the header writes the token.
    for authorization in [format!("bearer {token}"), format!("Bearer  {token}")] {
        let (status, body) = with_authorization(&app, &authorization, "requirements.show", &show).await;
        assert_eq!(status, 403, "{authorization:?} is the client's token too: {body}");
    }
    let (status, body) = with_token(&app, &token, "requirements.show", &show).await;
    assert_eq!(status, 403, "{body}");
    let (status, body) = with_token(&app, &token, "requirements.index", &json!({})).await;
    assert_eq!(status, 403, "{body}");
    assert!(body["message"].as_str().unwrap().starts_with(NOT_CLEARED), "{body}");

    clear(&app, &setup, "mcp-claude", "V2").await;
    let (status, body) = with_token(&app, &token, "requirements.show", &show).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["version"]["title"], "Intern");
    let (_, list) = with_token(&app, &token, "requirements.index", &json!({})).await;
    assert_eq!(titles(&list), ["Intern"], "{list}");

    // The door held down to V1 holds every client, whatever its model.
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) \
         VALUES ('mcp-client', 'V1', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    let (status, body) = with_token(&app, &token, "requirements.show", &show).await;
    assert_eq!(status, 404, "above the door an artefact is unknown (CLS-02.11): {body}");
    let (status, body) = with_token(&app, &token, "requirements.index", &json!({})).await;
    assert_eq!(status, 403, "{body}");

    let rows = logged().await;
    assert!(rows.iter().all(|row| row.0 && row.1 == "mcp-claude"), "{rows:?}");
    let contexts: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|row| (row.2.as_str(), row.3.as_str(), row.4.as_str()))
        .collect();
    assert_eq!(
        contexts,
        [
            ("V2", "refused", "requirements.show"),
            ("V2", "refused", "requirements.show"),
            ("V2", "refused", "requirements.show"),
            ("V2", "refused", "requirements.index"),
            ("V2", "allowed", "requirements.show"),
            ("V2", "allowed", "requirements.index"),
            ("V2", "refused", "requirements.index"),
        ],
        "every call the door or the model holds is refused; one that finds nothing (404) answers nothing"
    );
}

#[laravel::test]
async fn a_bearer_token_that_names_no_client_is_refused_req_cls_03_6_63ef(app: Application) {
    let setup = setup(&app).await;
    let token = register(&app, &setup.lead, "claude").await;
    let forged = format!("ulbmcp_{}", "a".repeat(48));
    for (bearer, why) in [
        (forged.as_str(), "a client token nobody registered"),
        (
            &token[7..],
            "the random part alone has the form of a reader token, none is issued",
        ),
        ("ulbmcp_", "a prefix only"),
        ("anything", "no token at all"),
    ] {
        let (status, body) = with_token(&app, bearer, "data_access.ai_clients.index", &json!({})).await;
        assert_eq!(status, 401, "{why}: {body}");
    }
    let response = app
        .get("/api/ai-clients")
        .header("authorization", format!("Bearer {token}"))
        .header("accept", "application/json")
        .await;
    assert_eq!(
        response.status().as_u16(),
        401,
        "a client token works at the MCP door only"
    );
    let (status, body) = doors::tool(&app, &setup.lead, command("data_access.ai_clients.index"), &json!({})).await;
    assert_eq!(status, 200, "the person's own session needs no token: {body}");
}

#[laravel::test]
async fn an_artefact_the_person_may_not_read_answers_404_whatever_the_model_req_cls_03_7_1190(app: Application) {
    let setup = setup(&app).await;
    let theirs = requirement(&app, &setup.stranger, &setup.other_space, "Fremd").await;
    let show = json!({ "requirement_id": theirs });
    let (status, body) = doors::rest(&app, &setup.lead, command("requirements.show"), &show).await;
    assert_eq!(
        status, 404,
        "the lead of team a does not see the institute's space: {body}"
    );
    let token = register(&app, &setup.lead, "claude").await;
    for class in [None, Some("V2")] {
        if let Some(class) = class {
            clear(&app, &setup, "mcp-claude", class).await;
        }
        let (status, body) = with_token(&app, &token, "requirements.show", &show).await;
        assert_eq!(status, 404, "model at {class:?}: {body}");
        assert!(!body.to_string().contains("Fremd"), "{body}");
        let missing = json!({ "requirement_id": theirs + 1000 });
        let (status, body) = with_token(&app, &token, "requirements.show", &missing).await;
        assert_eq!(status, 404, "a missing one alike, model at {class:?}: {body}");
    }
}

#[laravel::test]
async fn an_artefact_above_the_model_answers_its_reference_and_nothing_else_req_cls_03_8_8a4f(app: Application) {
    let setup = setup(&app).await;
    let internal = requirement(&app, &setup.lead, &setup.space, "Intern").await;
    let token = register(&app, &setup.lead, "claude").await;
    let (status, shown) = doors::rest(
        &app,
        &setup.lead,
        command("requirements.show"),
        &json!({ "requirement_id": internal }),
    )
    .await;
    assert_eq!(status, 200, "the person reads it: {shown}");
    let reference = shown["ref"].as_str().unwrap();
    let (status, body) = with_token(
        &app,
        &token,
        "requirements.show",
        &json!({ "requirement_id": internal }),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(
        body["message"],
        format!("{reference} „Intern“ (V2): {NOT_CLEARED}"),
        "reference, title, class and the refusal, nothing else"
    );
    assert!(!body.to_string().contains("Geheimer Inhalt"), "{body}");
    let (status, list) = with_token(&app, &token, "requirements.index", &json!({})).await;
    assert_eq!(status, 403, "a V1 model gets no intranet list: {list}");
    assert!(!list.to_string().contains("Intern"), "lists leave it out: {list}");
    let rows = logged().await;
    assert_eq!(
        rows[0].2, "V2",
        "the refused context is logged with its class: {rows:?}"
    );
    assert_eq!(rows[0].3, "refused");
    let reasons: Vec<(String,)> = laravel::db::query!("SELECT reason FROM ai_calls ORDER BY id")
        .select_as()
        .await
        .unwrap();
    assert_eq!(
        reasons[0].0,
        format!("{reference} (V2): {NOT_CLEARED}"),
        "the append-only log keeps reference and class, never the title"
    );
    assert!(reasons.iter().all(|row| !row.0.contains("Intern")), "{reasons:?}");
}

#[laravel::test]
async fn a_model_taken_off_the_list_starts_over_at_v1_when_listed_again(app: Application) {
    let setup = setup(&app).await;
    let internal = requirement(&app, &setup.lead, &setup.space, "Intern").await;
    let show = json!({ "requirement_id": internal });
    let token = register(&app, &setup.lead, "claude").await;
    clear(&app, &setup, "mcp-claude", "V2").await;
    assert_eq!(with_token(&app, &token, "requirements.show", &show).await.0, 200);

    for (name, status) in [
        ("data_access.ai_client_models.remove", 200),
        ("data_access.ai_client_models.add", 200),
    ] {
        let (got, body) = doors::rest(&app, &setup.clearers[0], command(name), &json!({ "model": "claude" })).await;
        assert_eq!(got, status, "{name}: {body}");
    }
    let (status, body) = with_token(&app, &token, "requirements.show", &show).await;
    assert_eq!(status, 403, "the old clearance went with the model: {body}");
    assert_eq!(
        ai_help(&app, &setup.lead, internal).await,
        json!({ "models": [], "highest": "V1" })
    );
}

#[laravel::test]
async fn an_ai_client_never_acts_with_the_clearing_key(app: Application) {
    let setup = setup(&app).await;
    clear(&app, &setup, "mcp-claude", "V2").await;
    let (status, body) = doors::rest(
        &app,
        &setup.clearers[0],
        command("data_access.ai_client_models.add"),
        &json!({ "model": "gpt" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let raise = json!({ "kind": "mcp-gpt", "class": "V2" });
    let (status, body) = doors::rest(
        &app,
        &setup.clearers[0],
        command("data_access.connections.clear"),
        &raise,
    )
    .await;
    assert_eq!((status, body["status"].as_str()), (200, Some("requested")), "{body}");

    // The second key holder's own AI client may not be the second person.
    let token = register(&app, &setup.clearers[1], "claude").await;
    for (name, input) in [
        ("data_access.connections.clear", raise.clone()),
        ("data_access.connections.index", json!({})),
        ("data_access.ai_client_models.add", json!({ "model": "mistral" })),
        ("data_access.ai_client_models.remove", json!({ "model": "gpt" })),
    ] {
        let (status, body) = with_token(&app, &token, name, &input).await;
        assert_eq!(status, 403, "{name}: {body}");
    }
    let (status, body) = doors::rest(
        &app,
        &setup.clearers[1],
        command("data_access.connections.clear"),
        &raise,
    )
    .await;
    assert_eq!(
        (status, body["status"].as_str()),
        (200, Some("cleared")),
        "the raise still waited for a person: {body}"
    );
}

#[laravel::test]
async fn a_client_model_helps_only_where_its_token_is_answered(app: Application) {
    let setup = setup(&app).await;
    let internal = requirement(&app, &setup.lead, &setup.space, "Intern").await;
    let show = json!({ "requirement_id": internal });
    // Stored at V1 directly: lowering below the default takes four eyes,
    // which CLS-02.7 tests.
    let stored = laravel::db::query!(
        "UPDATE artifact_classes SET class = 'V1', default_class = 'V1' WHERE artifact_prefix = 'REQ' AND artifact_number = {internal}"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(stored.rows_affected(), 1);
    assert_eq!(ai_help(&app, &setup.lead, internal).await["highest"], "V1");
    let token = register(&app, &setup.lead, "claude").await;
    let (status, body) = with_token(&app, &token, "requirements.show", &show).await;
    assert_eq!(status, 403, "a V1 model gets no intranet answer: {body}");
    assert_eq!(
        ai_help(&app, &setup.lead, internal).await,
        json!({ "models": [], "highest": "V1" }),
        "so it is not offered as help for a V1 artefact either"
    );
}

/// The class view of requirement `id` as `user` reads it.
async fn ai_help(app: &Application, user: &User, id: u64) -> Value {
    let (status, body) = doors::rest(
        app,
        user,
        command("requirements.show"),
        &json!({ "requirement_id": id }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    body["class"]["ai"].clone()
}

#[laravel::test]
async fn the_artefact_page_says_which_models_may_help_or_why_none_req_cls_03_9_f14c(app: Application) {
    let setup = setup(&app).await;
    let internal = requirement(&app, &setup.lead, &setup.space, "Intern").await;
    assert_eq!(
        ai_help(&app, &setup.lead, internal).await,
        json!({ "models": [], "highest": "V1" }),
        "a new client model starts at V1, below the V2 requirement"
    );

    clear(&app, &setup, "mcp-claude", "V2").await;
    assert_eq!(
        ai_help(&app, &setup.lead, internal).await,
        json!({ "models": ["claude"], "highest": "V2" })
    );

    // The door held down to V1 holds every client model with it.
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) \
         VALUES ('mcp-client', 'V1', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(
        ai_help(&app, &setup.lead, internal).await,
        json!({ "models": [], "highest": "V1" })
    );

    let (status, body) = doors::rest(
        &app,
        &setup.clearers[0],
        command("data_access.ai_client_models.remove"),
        &json!({ "model": "claude" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        ai_help(&app, &setup.lead, internal).await,
        json!({ "models": [], "highest": null }),
        "without any model nothing is cleared"
    );
}
