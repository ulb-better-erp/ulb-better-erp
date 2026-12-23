//! Feedback on a service draft (SLC-09.10, SLC-09.11, #709): the product
//! owner asks named persons a question with a deadline; each sees it on
//! the portal and answers until the deadline; the answers are stored on
//! the draft for its editors and product owner, `404` for anyone else.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

async fn kind(key: &str, isolated: bool, owns_services: bool) -> OrgUnitKind {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: owns_services
    })
    .await
    .unwrap()
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .unwrap()
}

async fn join(unit: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

/// Team Ausleihe with its lead (the draft's product owner) and a second
/// lead (an editor); a colleague in its sub-team Digitalisierung is asked,
/// another colleague there is not; a person in an isolated institute stays
/// unseen.
struct Org {
    lending: OrgUnit,
    owner: User,
    editor: User,
    asked: User,
    other: User,
    unseen: User,
}

async fn org() -> Org {
    let root = unit(None, &kind("directorate", false, false).await, "ULB").await;
    let team = kind("team", false, true).await;
    let lending = unit(Some(&root), &team, "Ausleihe").await;
    let digital = unit(Some(&lending), &team, "Digitalisierung").await;
    let institute = unit(Some(&root), &kind("institute", true, false).await, "Institut").await;
    let owner = join(&lending).await;
    let editor = join(&lending).await;
    for user in [&owner, &editor] {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, lending.id)
            .await
            .unwrap();
    }
    Org {
        asked: join(&digital).await,
        other: join(&digital).await,
        unseen: join(&unit(Some(&institute), &team, "Team I").await).await,
        owner,
        editor,
        lending,
    }
}

async fn draft(app: &Application, org: &Org) -> u64 {
    let input = json!({
        "owner_unit_id": org.lending.id,
        "values": { "name": "Fernleihe digital", "shortDescription": "Ein Dienst.", "visibilityLevel": "privat" },
    });
    let (status, body) = doors::rest(app, &org.owner, command("service_catalog.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

fn today() -> String {
    laravel::now().timestamp().strftime("%Y-%m-%d").to_string()
}

async fn ask(app: &Application, user: &User, service: u64, asked: &[u64]) -> (u16, Value) {
    let input = json!({ "service": service, "question": "Passt der Ablauf?", "due_on": today(), "asked": asked });
    doors::rest(app, user, command("service_catalog.feedback.ask"), &input).await
}

async fn mine(app: &Application, user: &User) -> Value {
    let (status, body) = doors::rest(app, user, command("service_catalog.feedback.mine"), &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["questions"].clone()
}

async fn answer(app: &Application, user: &User, feedback: u64, text: &str) -> (u16, Value) {
    let input = json!({ "feedback_id": feedback, "answer": text });
    doors::rest(app, user, command("service_catalog.feedback.answer"), &input).await
}

async fn feedback(app: &Application, user: &User, service: u64) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("service_catalog.feedback"),
        &json!({ "service": service }),
    )
    .await
}

/// The `sections` prop of `/portal` as `user` sees it.
async fn portal_sections(app: &Application, user: &User) -> Value {
    let response = app.get("/portal").acting_as(user).await;
    let page = response.assert_ok().assert_inertia();
    page.prop("sections").cloned().expect("the portal has sections")
}

#[laravel::test]
async fn the_product_owner_asks_and_the_portal_shows_the_deadline_req_slc_09_10_a0c8(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let (status, body) = ask(&app, &org.owner, id, &[org.asked.id]).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["requests"][0]["question"], "Passt der Ablauf?");
    assert_eq!(body["requests"][0]["due_on"], today());
    assert_eq!(body["requests"][0]["answers"][0]["user_id"], org.asked.id);
    assert_eq!(body["requests"][0]["answers"][0]["answer"], Value::Null);
    // The person asked sees it with its deadline, on the portal too.
    let questions = mine(&app, &org.asked).await;
    assert_eq!(questions[0]["name"], "Fernleihe digital");
    assert_eq!(questions[0]["question"], "Passt der Ablauf?");
    assert_eq!(questions[0]["due_on"], today());
    assert_eq!(questions[0]["open"], true);
    let sections = portal_sections(&app, &org.asked).await;
    assert_eq!(sections["service_feedback"]["questions"], questions);
    // Nobody else is asked.
    assert_eq!(mine(&app, &org.other).await, json!([]));
    // The person asked is now a stakeholder of the draft.
    let (status, parties) = doors::rest(
        &app,
        &org.owner,
        command("service_catalog.parties"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 200, "{parties}");
    assert!(
        parties["parties"]
            .as_array()
            .unwrap()
            .iter()
            .any(|party| party["user_id"] == org.asked.id && party["role"] == "stakeholder"),
        "{parties}"
    );
}

#[laravel::test]
async fn only_the_product_owner_asks_and_only_persons_they_see(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let (status, _) = ask(&app, &org.editor, id, &[org.asked.id]).await;
    assert_eq!(status, 403, "an editor who is not the product owner does not ask");
    let (status, _) = ask(&app, &org.asked, id, &[org.other.id]).await;
    assert_eq!(status, 403, "a reader who is not the product owner does not ask");
    let (status, _) = ask(&app, &org.unseen, id, &[org.other.id]).await;
    assert_eq!(status, 404, "who does not read the draft gets 404");
    let (status, body) = ask(&app, &org.owner, id, &[org.unseen.id]).await;
    assert_eq!(status, 422, "a person the owner does not see: {body}");
    let (status, _) = ask(&app, &org.owner, id, &[org.owner.id]).await;
    assert_eq!(status, 422, "not themselves");
    let (status, _) = ask(&app, &org.owner, id, &[]).await;
    assert_eq!(status, 422, "somebody");
    for (question, due) in [
        ("  ", today()),
        ("Gut?", "2001-01-01".to_owned()),
        ("Gut?", "morgen".to_owned()),
    ] {
        let input = json!({ "service": id, "question": question, "due_on": due, "asked": [org.asked.id] });
        let (status, body) = doors::rest(&app, &org.owner, command("service_catalog.feedback.ask"), &input).await;
        assert_eq!(status, 422, "{question} {due}: {body}");
    }
    assert_eq!(mine(&app, &org.asked).await, json!([]), "nothing refused was stored");
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert_eq!(body["may_ask"], true);
    let choices: Vec<u64> = body["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_u64().unwrap())
        .collect();
    assert!(choices.contains(&org.asked.id) && !choices.contains(&org.unseen.id) && !choices.contains(&org.owner.id));
    let (_, body) = feedback(&app, &org.editor, id).await;
    assert_eq!(
        (body["may_ask"].clone(), body["choices"].clone()),
        (json!(false), json!([]))
    );
}

#[laravel::test]
async fn an_answer_is_stored_for_the_editors_and_404_for_anyone_else_req_slc_09_11_7655(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    let question = mine(&app, &org.asked).await[0]["feedback_id"].as_u64().unwrap();
    let (status, body) = answer(&app, &org.asked, question, "  Ja, aber der Abholschein fehlt.  ").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["questions"][0]["answer"], "Ja, aber der Abholschein fehlt.");
    // A later answer replaces the earlier one.
    answer(&app, &org.asked, question, "Ja.").await;
    for reader in [&org.owner, &org.editor] {
        let (status, body) = feedback(&app, reader, id).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["requests"][0]["answers"][0]["answer"], "Ja.");
        assert_eq!(body["requests"][0]["answers"][0]["name"], org.asked.name.as_str());
    }
    // The person asked, another colleague and the unseen person get 404.
    for stranger in [&org.asked, &org.other, &org.unseen] {
        let (status, _) = feedback(&app, stranger, id).await;
        assert_eq!(status, 404);
    }
    // Nobody answers a question put to somebody else.
    let (status, _) = answer(&app, &org.other, question, "Ich auch.").await;
    assert_eq!(status, 404);
    let (status, _) = answer(&app, &org.owner, question, "Ich auch.").await;
    assert_eq!(status, 404);
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert_eq!(body["requests"][0]["answers"][0]["answer"], "Ja.");
    // A refused text changes nothing.
    for wrong in ["   ".to_owned(), "a\u{7}b".to_owned(), "x".repeat(2001)] {
        let (status, _) = answer(&app, &org.asked, question, &wrong).await;
        assert_eq!(status, 422);
    }
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert_eq!(body["requests"][0]["answers"][0]["answer"], "Ja.");
}

#[laravel::test]
async fn no_answer_after_the_deadline(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    laravel::db::query!("UPDATE service_feedback_requests SET due_on = '2001-01-01' WHERE service_id = {id}")
        .statement()
        .await
        .unwrap();
    let questions = mine(&app, &org.asked).await;
    assert_eq!(questions[0]["open"], false);
    let (status, _) = answer(
        &app,
        &org.asked,
        questions[0]["feedback_id"].as_u64().unwrap(),
        "Zu spät.",
    )
    .await;
    assert_eq!(status, 422);
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert_eq!(body["requests"][0]["open"], false);
    assert_eq!(body["requests"][0]["answers"][0]["answer"], Value::Null);
}

#[laravel::test]
async fn a_draft_holds_at_most_twenty_open_questions(app: Application) {
    use ulb_bundle_service_catalog::feedback::MAX_OPEN;
    let org = org().await;
    let id = draft(&app, &org).await;
    for _ in 0..MAX_OPEN - 1 {
        let (status, body) = ask(&app, &org.owner, id, &[org.asked.id]).await;
        assert_eq!(status, 201, "{body}");
    }
    let once = [org.asked.id];
    let answers = app::testing::at_once((0..4).map(|_| ask(&app, &org.owner, id, &once))).await;
    let mut statuses: Vec<u16> = answers.iter().map(|(status, _)| *status).collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 422, 422, 422], "one more question, at once or not");
    assert!(answers.iter().any(|(_, body)| {
        body["message"]
            .as_str()
            .is_some_and(|text| text.contains("höchstens 20 offene Fragen"))
    }));
    let (status, _) = ask(&app, &org.owner, id, &[org.asked.id]).await;
    assert_eq!(status, 422, "at most {MAX_OPEN} open questions");
    // A question whose deadline passed no longer counts.
    laravel::db::query!(
        "UPDATE service_feedback_requests SET due_on = '2001-01-01'
         WHERE id = (SELECT min(id) FROM service_feedback_requests WHERE service_id = {id})"
    )
    .statement()
    .await
    .unwrap();
    let (status, body) = ask(&app, &org.owner, id, &[org.asked.id]).await;
    assert_eq!(status, 201, "{body}");
}

#[laravel::test]
async fn a_flagged_draft_leaves_the_portal_and_takes_no_answer(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    let question = mine(&app, &org.asked).await[0]["feedback_id"].as_u64().unwrap();
    let (now, owner) = (laravel::now().timestamp(), org.owner.id);
    laravel::db::query!(
        "INSERT INTO v4_flags (artifact_prefix, artifact_number, state, flagged_by, created_at, updated_at)
         VALUES ('SV', {id}, 'flagged', {owner}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(mine(&app, &org.asked).await, json!([]));
    let (status, _) = answer(&app, &org.asked, question, "Ja.").await;
    assert_eq!(status, 404);
}

#[laravel::test]
async fn feedback_goes_with_its_draft(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    laravel::db::query!("DELETE FROM services WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let left: Option<i64> = laravel::db::query!("SELECT count(*) FROM service_feedback")
        .scalar()
        .await
        .unwrap();
    assert_eq!(left, Some(0));
    assert_eq!(mine(&app, &org.asked).await, json!([]));
}

#[laravel::test]
async fn both_doors_answer_alike(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let input = json!({ "service": id, "question": "Passt der Ablauf?", "due_on": today(), "asked": [org.asked.id] });
    let (status, body) = doors::tool(&app, &org.owner, command("service_catalog.feedback.ask"), &input).await;
    assert_eq!(status, 201, "{body}");
    let (rest, rest_body) = feedback(&app, &org.owner, id).await;
    let (mcp, mcp_body) = doors::tool(
        &app,
        &org.owner,
        command("service_catalog.feedback"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!((rest, &rest_body), (mcp, &mcp_body));
    let (status, _) = doors::tool(
        &app,
        &org.other,
        command("service_catalog.feedback"),
        &json!({ "service": id }),
    )
    .await;
    assert_eq!(status, 404);
    let question = mine(&app, &org.asked).await[0]["feedback_id"].as_u64().unwrap();
    let input = json!({ "feedback_id": question, "answer": "Ja." });
    let (status, body) = doors::tool(&app, &org.asked, command("service_catalog.feedback.answer"), &input).await;
    assert_eq!(status, 200, "{body}");
    let (status, _) = doors::tool(&app, &org.other, command("service_catalog.feedback.answer"), &input).await;
    assert_eq!(status, 404);
}

/// RCH-02: whom the product owner may ask lists only persons they see; the
/// persons asked are the draft's stakeholders, so its editors see them by
/// name (SLC-09.2), and nobody else gets the list.
#[laravel::test]
async fn asked_persons_are_named_only_to_the_drafts_editors(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let (_, body) = feedback(&app, &org.owner, id).await;
    let choices: Vec<u64> = body["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_u64().unwrap())
        .collect();
    assert!(
        !choices.contains(&org.unseen.id),
        "a person the owner does not see is no choice"
    );
    ask(&app, &org.owner, id, &[org.asked.id, org.other.id]).await;
    let (_, body) = feedback(&app, &org.editor, id).await;
    let named: Vec<&str> = body["requests"][0]["answers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| answer["name"].as_str().unwrap())
        .collect();
    assert_eq!(named, [org.asked.name.as_str(), org.other.name.as_str()]);
    for stranger in [&org.asked, &org.unseen] {
        let (status, body) = feedback(&app, stranger, id).await;
        assert_eq!(status, 404);
        assert!(!body.to_string().contains(&org.other.name), "no name leaks");
    }
    let questions = mine(&app, &org.asked).await;
    assert!(questions[0].get("asked_by").is_none() && !questions.to_string().contains(&org.other.name));
}

async fn stakeholder(service: u64, person: u64) {
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO service_parties (service_id, user_id, role, point, created_at, updated_at)
         VALUES ({service}, {person}, 'stakeholder', 0, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
}

async fn make_product_owner(service: u64, person: u64) {
    laravel::db::query!(
        "UPDATE service_parties SET user_id = {person} WHERE service_id = {service} AND role = 'product_owner'"
    )
    .statement()
    .await
    .unwrap();
}

fn choice_ids(body: &Value) -> Vec<u64> {
    body["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_u64().unwrap())
        .collect()
}

#[laravel::test]
async fn being_asked_makes_no_idea_of_ones_own(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    let (status, ideas) = doors::rest(&app, &org.asked, command("service_catalog.ideas"), &json!({})).await;
    assert_eq!(status, 200, "{ideas}");
    assert_eq!(ideas["ideas"], json!([]), "a question is no idea of theirs");
    let sections = portal_sections(&app, &org.asked).await;
    assert_eq!(sections["service_ideas"]["ideas"], json!([]));
}

/// A stakeholder the product owner does not see (an idea submitter from
/// elsewhere) is asked by an editor-owner by name; a product owner who is
/// no editor neither gets them as a choice nor learns their name; a former
/// product owner who is no editor gets 404.
#[laravel::test]
async fn a_product_owner_who_is_no_editor_names_only_whom_they_see(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    stakeholder(id, org.unseen.id).await;
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert!(
        choice_ids(&body).contains(&org.unseen.id),
        "an editor sees the stakeholders"
    );
    let (status, body) = ask(&app, &org.owner, id, &[org.unseen.id]).await;
    assert_eq!(status, 201, "{body}");
    let question = mine(&app, &org.unseen).await[0]["feedback_id"].as_u64().unwrap();
    answer(&app, &org.unseen, question, "Gute Idee.").await;

    make_product_owner(id, org.asked.id).await;
    let (status, body) = feedback(&app, &org.asked, id).await;
    assert_eq!(status, 200, "a product owner reads the answers: {body}");
    let first = &body["requests"][0]["answers"][0];
    assert_eq!(first["answer"], "Gute Idee.");
    assert_eq!(
        (first["user_id"].clone(), first["name"].clone()),
        (Value::Null, Value::Null)
    );
    assert!(!body.to_string().contains(&org.unseen.name));
    assert!(
        !choice_ids(&body).contains(&org.unseen.id),
        "no stakeholder they do not see"
    );
    let (status, _) = ask(&app, &org.asked, id, &[org.unseen.id]).await;
    assert_eq!(status, 422);
    let (status, body) = ask(&app, &org.asked, id, &[org.other.id]).await;
    assert_eq!(status, 201, "{body}");

    make_product_owner(id, org.other.id).await;
    let (status, _) = feedback(&app, &org.asked, id).await;
    assert_eq!(status, 404, "a former product owner who is no editor");
    let (status, _) = ask(&app, &org.asked, id, &[org.owner.id]).await;
    assert_eq!(status, 403);
}

#[laravel::test]
async fn a_disabled_account_is_never_asked(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let gone = join(&org.lending).await;
    let gone_id = gone.id;
    laravel::db::query!("UPDATE users SET disabled_at = now() WHERE id = {gone_id}")
        .statement()
        .await
        .unwrap();
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert!(!choice_ids(&body).contains(&gone.id));
    assert!(choice_ids(&body).contains(&org.asked.id));
    let (status, body) = ask(&app, &org.owner, id, &[gone.id]).await;
    assert_eq!(status, 422, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("kann hier nicht gefragt werden")
    );
}

#[laravel::test]
async fn a_retired_service_takes_no_question_and_no_answer(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    laravel::db::query!("UPDATE services SET phase = 'operate', retirement = 'announced' WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let (status, _) = ask(&app, &org.owner, id, &[org.asked.id]).await;
    assert_eq!(status, 201, "an announced end still takes questions");
    laravel::db::query!("UPDATE services SET retirement = 'retired' WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let (status, body) = ask(&app, &org.owner, id, &[org.asked.id]).await;
    assert_eq!(status, 422);
    assert!(body["message"].as_str().unwrap().contains("eingestellt"));
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert_eq!(
        (body["may_ask"].clone(), body["choices"].clone()),
        (json!(false), json!([]))
    );
    assert_eq!(body["requests"][0]["open"], false);
    let questions = mine(&app, &org.asked).await;
    assert_eq!(questions[0]["open"], false);
    let (status, body) = answer(&app, &org.asked, questions[0]["feedback_id"].as_u64().unwrap(), "Ja.").await;
    assert_eq!(
        (status, body["message"].clone()),
        (422, json!("Die Frist ist abgelaufen."))
    );
}

#[laravel::test]
async fn a_hidden_unit_takes_its_questions_off_the_portal(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    let question = mine(&app, &org.asked).await[0]["feedback_id"].as_u64().unwrap();
    let (unit, owner, now) = (org.lending.id, org.owner.id, laravel::now().timestamp());
    laravel::db::query!(
        "INSERT INTO v4_flags (artifact_prefix, artifact_number, state, flagged_by, created_at, updated_at)
         VALUES ('ORG', {unit}, 'flagged', {owner}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    assert_eq!(mine(&app, &org.asked).await, json!([]));
    let (status, _) = answer(&app, &org.asked, question, "Ja.").await;
    assert_eq!(status, 404);
}

#[laravel::test]
async fn the_catalog_switch_takes_the_portal_section_away(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    ask(&app, &org.owner, id, &[org.asked.id]).await;
    assert!(
        portal_sections(&app, &org.asked)
            .await
            .get("service_feedback")
            .is_some()
    );
    app::registry::set_switch("service-catalog", 0, false).await.unwrap();
    assert!(
        portal_sections(&app, &org.asked)
            .await
            .get("service_feedback")
            .is_none()
    );
}

#[laravel::test]
async fn refused_inputs_change_nothing(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let many: Vec<u64> = (0..31).map(|n| 1_000_000 + n).collect();
    let (status, body) = ask(&app, &org.owner, id, &many).await;
    assert_eq!(status, 422, "{body}");
    let (status, body) = ask(&app, &org.owner, id, &[org.asked.id, org.asked.id]).await;
    assert_eq!(status, 201, "a repeated id counts once: {body}");
    assert_eq!(body["requests"][0]["answers"].as_array().unwrap().len(), 1);
    let input = json!({ "service": id, "question": "Ja\u{202E}nein", "due_on": today(), "asked": [org.asked.id] });
    let (status, _) = doors::rest(&app, &org.owner, command("service_catalog.feedback.ask"), &input).await;
    assert_eq!(status, 422, "a direction override");
    let (_, body) = feedback(&app, &org.owner, id).await;
    assert_eq!(body["requests"].as_array().unwrap().len(), 1);
}

#[laravel::test]
async fn a_deadline_ends_with_its_day_in_berlin(_app: Application) {
    use app::bundles::service_catalog::feedback::local_day;
    let at = |text: &str| text.parse::<laravel::time::Timestamp>().unwrap();
    assert_eq!(local_day(at("2026-12-22T22:59:59Z")), "2026-12-22");
    assert_eq!(local_day(at("2026-12-22T23:00:00Z")), "2026-12-23", "winter: UTC+1");
    assert_eq!(local_day(at("2026-07-01T21:59:59Z")), "2026-07-01");
    assert_eq!(local_day(at("2026-07-01T22:00:00Z")), "2026-07-02", "summer: UTC+2");
}
