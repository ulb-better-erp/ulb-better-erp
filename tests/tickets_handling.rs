//! Handling of tickets (#50, TKT-05): status by hand, deadline from the SLA
//! or by hand, internal notes that never reach the requester, text blocks
//! with placeholders. The pure rules are tested in
//! `crates/bundles/tickets/src/handling_tests.rs` and `text_blocks_tests.rs`;
//! these tests check the commands (REST and MCP), rights and pages.

mod doors;
mod ticket_fixture;

use app::bundles::tickets::{TicketTextBlock, set_sla_deadline};
use app::org::OrgUnit;
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;
use ticket_fixture::{fixture, open_desk, ticket_id};

fn path(id: u64, what: &str) -> String {
    format!("/api/tickets/{id}/{what}")
}

fn blocks_path(space: &Space) -> String {
    format!("/api/spaces/{}/ticket-text-blocks", space.id)
}

/// The time `seconds` from now, RFC 3339.
fn from_now(seconds: i64) -> Timestamp {
    Timestamp::from_second(laravel::now().timestamp().as_second() + seconds).unwrap()
}

#[laravel::test]
async fn the_team_sets_the_status_by_hand_req_tkt_05_5_a82c(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Drucker streikt").await;
    for status in ["open", "waiting", "resolved", "closed", "new", "open"] {
        let view = app
            .put(path(id, "status"))
            .acting_as(&f.member)
            .json(json!({ "status": status }))
            .await
            .assert_ok()
            .json();
        assert_eq!(view["status"], status);
    }
    app.put(path(id, "status"))
        .acting_as(&f.member)
        .json(json!({ "status": "erledigt" }))
        .await
        .assert_unprocessable()
        .assert_see("Das Feld „status“ hat keinen der erlaubten Werte.");
    // The requester reads the status but does not set it; others see nothing.
    app.put(path(id, "status"))
        .acting_as(&f.requester)
        .json(json!({ "status": "closed" }))
        .await
        .assert_forbidden();
    app.put(path(id, "status"))
        .acting_as(&f.other)
        .json(json!({ "status": "closed" }))
        .await
        .assert_not_found();
    let own = app
        .get(format!("/api/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert_eq!(own["status"], "open");
    let queue = app
        .get(format!("/api/spaces/{}/tickets", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(queue["tickets"][0]["status"], "open");
    Ok(())
}

#[laravel::test]
async fn a_deadline_comes_from_the_sla_or_is_set_by_hand_req_tkt_05_3_e585(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Frist").await;
    let show = async |user| {
        app.get(format!("/api/tickets/{id}"))
            .acting_as(user)
            .await
            .assert_ok()
            .json()
    };
    assert_eq!(show(&f.member).await["deadline"], Value::Null);

    // The SLA's deadline.
    let sla = from_now(3_600);
    set_sla_deadline(id, Some(sla)).await?;
    let view = show(&f.member).await;
    assert_eq!(view["deadline"], json!({ "at": sla.to_string(), "source": "sla" }));
    assert_eq!(view["overdue"], false);

    // One set by hand wins; taking it away brings the SLA's back.
    let manual = from_now(7_200);
    let view = app
        .put(path(id, "deadline"))
        .acting_as(&f.member)
        .json(json!({ "due_at": manual.to_string() }))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        view["deadline"],
        json!({ "at": manual.to_string(), "source": "manual" })
    );
    // A later SLA run keeps the hand-set deadline in force.
    set_sla_deadline(id, Some(from_now(60))).await?;
    assert_eq!(show(&f.member).await["deadline"]["source"], "manual");
    let view = app
        .put(path(id, "deadline"))
        .acting_as(&f.member)
        .json(json!({ "due_at": null }))
        .await
        .assert_ok()
        .json();
    assert_eq!(view["deadline"]["source"], "sla");

    // Past deadlines are overdue until the team is done.
    set_sla_deadline(id, Some(from_now(-60))).await?;
    assert_eq!(show(&f.member).await["overdue"], true);
    app.put(path(id, "status"))
        .acting_as(&f.member)
        .json(json!({ "status": "resolved" }))
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "overdue": false }));

    // Refused: not a time, before the ticket, more than a year after.
    for (due_at, message) in [
        ("morgen", "keine Zeitangabe"),
        ("2000-01-01T00:00:00Z", "vor dem Eingang"),
        (&from_now(400 * 86_400).to_string(), "366 Tage"),
    ] {
        app.put(path(id, "deadline"))
            .acting_as(&f.member)
            .json(json!({ "due_at": due_at }))
            .await
            .assert_unprocessable()
            .assert_see(message);
    }
    // The requester neither sets nor reads it.
    app.put(path(id, "deadline"))
        .acting_as(&f.requester)
        .json(json!({ "due_at": manual.to_string() }))
        .await
        .assert_forbidden();
    let own = show(&f.requester).await;
    assert!(own.get("deadline").is_none() && own.get("overdue").is_none(), "{own}");
    let mine = app.get("/api/tickets").acting_as(&f.requester).await.assert_ok().json();
    assert!(mine["tickets"][0].get("deadline").is_none(), "{mine}");
    let queue = app
        .get(format!("/api/spaces/{}/tickets", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(queue["tickets"][0]["deadline"]["source"], "sla");
    // The SLA's entry point answers 404 for an unknown ticket.
    let missing = set_sla_deadline(999_999, None).await;
    assert_eq!(missing.err().map(|error| error.status().as_u16()), Some(404));
    Ok(())
}

#[laravel::test]
async fn internal_notes_never_reach_the_requester_req_tkt_05_2_070e(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Notiz").await;
    app.post(path(id, "notes"))
        .acting_as(&f.member)
        .json(json!({ "body": "Kollege Otto fragen, geheim." }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "internal": true, "side": "team" }));
    app.post(path(id, "entries"))
        .acting_as(&f.member)
        .json(json!({ "body": "Wir schauen nach." }))
        .await
        .assert_created();

    let team = app
        .get(format!("/api/tickets/{id}"))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    let entries: Vec<(&str, bool)> = team["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["body"].as_str().unwrap(), entry["internal"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        entries,
        [
            ("Bitte helfen Sie mir.", false),
            ("Kollege Otto fragen, geheim.", true),
            ("Wir schauen nach.", false)
        ]
    );
    // Not on REST, MCP or the page of the requester.
    let show = app::registry::command("tickets.show").unwrap();
    let rest = doors::rest(&app, &f.requester, show, &json!({ "ticket_id": id })).await;
    let mcp = doors::tool(&app, &f.requester, show, &json!({ "ticket_id": id })).await;
    for body in [&rest.1, &mcp.1] {
        assert!(!body.to_string().contains("geheim"), "{body}");
        assert_eq!(body["entries"].as_array().unwrap().len(), 2, "{body}");
    }
    let page = app.get(format!("/tickets/{id}")).acting_as(&f.requester).await;
    page.assert_ok();
    assert!(page.text().contains("Bitte helfen Sie mir."));
    assert!(!page.text().contains("geheim"));
    // The requester cannot write one; a stranger sees nothing; empty is refused.
    app.post(path(id, "notes"))
        .acting_as(&f.requester)
        .json(json!({ "body": "Ich auch" }))
        .await
        .assert_forbidden();
    app.post(path(id, "notes"))
        .acting_as(&f.other)
        .json(json!({ "body": "Ich auch" }))
        .await
        .assert_not_found();
    app.post(path(id, "notes"))
        .acting_as(&f.member)
        .json(json!({ "body": "  " }))
        .await
        .assert_unprocessable()
        .assert_see("Der Text ist leer.");
    app.assert_database_count("ticket_entries", 3).await;
    Ok(())
}

#[laravel::test]
async fn text_blocks_are_kept_by_who_manages_the_space(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let created = app
        .post(blocks_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "title": "Eingang", "body": "Hallo {{requester}}, wir haben {{ticket}} erhalten." }))
        .await
        .assert_created()
        .json();
    let block = created["id"].as_u64().unwrap();
    // Unknown placeholders and empty titles are refused.
    app.post(blocks_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "title": "Kaputt", "body": "Gruß, {{agent}}" }))
        .await
        .assert_unprocessable()
        .assert_see("Den Platzhalter {{agent}} gibt es nicht.");
    app.post(blocks_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "title": " ", "body": "Text" }))
        .await
        .assert_unprocessable();
    // A member reads, does not write; a stranger sees nothing.
    let list = app
        .get(blocks_path(&f.space))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(list["text_blocks"][0]["title"], "Eingang");
    assert_eq!(
        list["placeholders"],
        json!(["{{ticket}}", "{{subject}}", "{{requester}}", "{{desk}}"])
    );
    app.post(blocks_path(&f.space))
        .acting_as(&f.member)
        .json(json!({ "title": "X", "body": "Y" }))
        .await
        .assert_forbidden();
    app.get(blocks_path(&f.space))
        .acting_as(&f.requester)
        .await
        .assert_not_found();

    // Change and remove; a block of another space is not found through this one.
    let team = OrgUnit::find(f.space.team_id).await?.unwrap();
    let second = create!(OrgUnit {
        parent_id: Some(team.id),
        kind_id: team.kind_id,
        name: "Zweites Team"
    })
    .await?;
    let other_space = create!(Space {
        team_id: second.id,
        name: "Zweiter Raum",
        class: "V2"
    })
    .await?;
    let block_path = format!("{}/{block}", blocks_path(&f.space));
    app.put(&block_path)
        .acting_as(&f.manager)
        .json(json!({ "title": "Eingangsbestätigung", "body": "Danke, {{requester}}." }))
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "title": "Eingangsbestätigung" }));
    app.put(format!("{}/{block}", blocks_path(&other_space)))
        .acting_as(&f.manager)
        .json(json!({ "title": "X", "body": "Y" }))
        .await
        .assert_not_found();
    app.delete(&block_path).acting_as(&f.member).await.assert_forbidden();
    app.delete(&block_path).acting_as(&f.manager).await.assert_ok();
    app.assert_database_count("ticket_text_blocks", 0).await;

    // At most 200 per space.
    for n in 0..200 {
        create!(TicketTextBlock {
            space_id: f.space.id,
            title: format!("Baustein {n}"),
            body: "Text"
        })
        .await?;
    }
    app.post(blocks_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "title": "Einer zu viel", "body": "Text" }))
        .await
        .assert_unprocessable()
        .assert_see("höchstens 200 Textbausteine");
    Ok(())
}

#[laravel::test]
async fn text_blocks_are_filled_in_for_a_ticket_req_tkt_05_1_807d(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Drucker streikt").await;
    let block = app
        .post(blocks_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "title": "Eingang", "body": "Hallo {{requester}}, {{desk}} hat {{ticket}} „{{subject}}“ erhalten." }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();
    let rendered = app
        .get(format!("/api/tickets/{id}/text-blocks/{block}"))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(
        rendered["text"],
        format!("Hallo Rita, IT-Service hat TK-{id} „Drucker streikt“ erhalten.")
    );
    app.get(format!("/api/tickets/{id}/text-blocks/{block}"))
        .acting_as(&f.requester)
        .await
        .assert_forbidden();
    app.get(format!("/api/tickets/{id}/text-blocks/999999"))
        .acting_as(&f.member)
        .await
        .assert_not_found();
    // A requester known only by mail address is named by it.
    let mail = app::bundles::tickets::open_ticket(
        f.space.id,
        app::bundles::tickets::Requester::Email("rita@example.org".into()),
        "Per Mail",
        "Text",
        app::bundles::tickets::Channel::Mail,
    )
    .await?;
    let rendered = app
        .get(format!("/api/tickets/{}/text-blocks/{block}", mail.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert!(
        rendered["text"]
            .as_str()
            .unwrap()
            .starts_with("Hallo rita@example.org,")
    );
    Ok(())
}

#[laravel::test]
async fn rest_and_mcp_answer_alike_for_handling(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Parität").await;
    let store = app::registry::command("tickets.text_blocks.store").unwrap();
    let (status, block) = doors::tool(
        &app,
        &f.manager,
        store,
        &json!({ "space_id": f.space.id, "title": "MCP", "body": "{{ticket}}" }),
    )
    .await;
    assert_eq!(status, 201, "{block}");
    let block = block["id"].as_u64().unwrap();
    for (command, input) in [
        ("tickets.text_blocks.list", json!({ "space_id": f.space.id })),
        (
            "tickets.text_blocks.render",
            json!({ "ticket_id": id, "text_block_id": block }),
        ),
        ("tickets.status.update", json!({ "ticket_id": id, "status": "waiting" })),
        ("tickets.deadline.update", json!({ "ticket_id": id, "due_at": null })),
    ] {
        let command = app::registry::command(command).unwrap();
        let rest = doors::rest(&app, &f.manager, command, &input).await;
        let mcp = doors::tool(&app, &f.manager, command, &input).await;
        assert_eq!(rest, mcp, "{}", command.name);
        assert_eq!(rest.0, 200, "{}", command.name);
    }
    let note = app::registry::command("tickets.notes.store").unwrap();
    let input = json!({ "ticket_id": id, "body": "intern" });
    assert_eq!(doors::rest(&app, &f.member, note, &input).await.0, 201);
    assert_eq!(doors::tool(&app, &f.member, note, &input).await.0, 201);
    // Refusals agree too.
    assert_eq!(doors::rest(&app, &f.requester, note, &input).await.0, 403);
    assert_eq!(doors::tool(&app, &f.requester, note, &input).await.0, 403);
    let bad = json!({ "space_id": f.space.id, "title": "X", "body": "{{agent}}" });
    assert_eq!(doors::rest(&app, &f.manager, store, &bad).await.0, 422);
    assert_eq!(doors::tool(&app, &f.manager, store, &bad).await.0, 422);
    let update = app::registry::command("tickets.text_blocks.update").unwrap();
    let destroy = app::registry::command("tickets.text_blocks.destroy").unwrap();
    let edit = json!({ "space_id": f.space.id, "text_block_id": block, "title": "Neu", "body": "{{desk}}" });
    assert_eq!(
        doors::rest(&app, &f.manager, update, &edit).await,
        doors::tool(&app, &f.manager, update, &edit).await
    );
    let gone = json!({ "space_id": f.space.id, "text_block_id": block });
    assert_eq!(doors::tool(&app, &f.member, destroy, &gone).await.0, 403);
    assert_eq!(doors::tool(&app, &f.manager, destroy, &gone).await.0, 200);
    assert_eq!(doors::rest(&app, &f.manager, destroy, &gone).await.0, 404);
    Ok(())
}

#[laravel::test]
async fn the_pages_show_the_teams_tools(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Seiten").await;
    let block = create!(TicketTextBlock {
        space_id: f.space.id,
        title: "Eingang",
        body: "Hallo {{requester}}"
    })
    .await?;
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("tickets/Show")
        .equals("text_blocks", json!([{ "id": block.id, "title": "Eingang" }]))
        .equals("statuses", json!(["new", "open", "waiting", "resolved", "closed"]))
        .equals("ticket.deadline", Value::Null);
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("text_blocks", json!([]));
    app.get(format!("/ticket-text-blocks/{}", f.space.id))
        .acting_as(&f.manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("tickets/TextBlocks")
        .equals("manages", true)
        .equals("text_blocks.0.body", "Hallo {{requester}}");
    app.get(format!("/ticket-text-blocks/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("manages", false);
    app.get(format!("/ticket-text-blocks/{}", f.space.id))
        .acting_as(&f.requester)
        .await
        .assert_not_found();
    app.get("/ticket-text-blocks/abc")
        .acting_as(&f.member)
        .await
        .assert_not_found();
    Ok(())
}
