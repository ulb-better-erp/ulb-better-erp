//! Certified dashboards (#417, BI-13): reviewed files imported by the
//! platform, read-only for persons, a copy is editable.

mod bi_fixture;
mod doors;

use app::bundles::bi_platform::certified::{self, FileOutcome};
use app::bundles::bi_platform::dashboards::{EDIT, Imported};
use app::models::User;
use bi_fixture::{command, dataset, org, person, service};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::zone::data_access::READ_V2;

struct Board {
    space: app::spaces::Space,
    editor: User,
}

async fn board() -> Board {
    let org = org().await;
    let [a, _] = &org.teams;
    service("component:default/opac", "V2", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    let space = create!(app::spaces::Space {
        team_id: a.id,
        name: "Katalog",
        class: "V2"
    })
    .await
    .unwrap();
    Board {
        space,
        editor: person(a, &[EDIT, READ_V2], a, &org.root).await,
    }
}

fn spec(title: &str) -> String {
    json!({
        "spec": "ulb-dashboard/1",
        "title": title,
        "tiles": [{ "id": "t1", "title": "Summe",
                    "query": { "model": "opac_tickets_per_day", "measures": ["tickets"] },
                    "chart": { "kind": "kpi", "y": "tickets" } }]
    })
    .to_string()
}

async fn import(board: &Board, path: &str, text: &str) -> FileOutcome {
    certified::import(&[(path, text)], "", board.editor.id)
        .await
        .unwrap()
        .remove(0)
}

#[laravel::test]
async fn a_certified_dashboard_refuses_save_and_a_copy_is_editable_req_bi_13_2_a316(app: Application) {
    let board = board().await;
    // The directory names the team (`team-a`) or the space (`katalog`).
    let outcome = import(&board, "team-a/tickets.json", &spec("Geprüft")).await;
    assert_eq!((outcome.imported, outcome.problem), (Some(Imported::Created), None));
    let id = outcome.dashboard_id.unwrap();
    let save = json!({ "dashboard_id": id, "spec": serde_json::from_str::<Value>(&spec("Anders")).unwrap(), "origin": "builder" });
    for (name, input) in [
        ("bi_platform.dashboards.save", save),
        (
            "bi_platform.dashboards.restore",
            json!({ "dashboard_id": id, "version": 1 }),
        ),
    ] {
        let (status, body) = doors::rest(&app, &board.editor, command(name), &input).await;
        assert_eq!(status, 403, "{name}: {body}");
        assert!(body.to_string().contains("save a copy"), "{body}");
    }
    let (_, shown) = doors::rest(
        &app,
        &board.editor,
        command("bi_platform.dashboards.show"),
        &json!({ "dashboard_id": id }),
    )
    .await;
    assert_eq!(
        (shown["certified"].clone(), shown["version"]["origin"].clone()),
        (json!(true), json!("file"))
    );
    app.get(format!("/bi/builder?dashboard={id}"))
        .acting_as(&board.editor)
        .await
        .assert_forbidden();

    let page = app
        .get(format!("/bi/builder?copy={id}"))
        .acting_as(&board.editor)
        .await
        .assert_ok()
        .assert_inertia();
    let start = page.prop("start").cloned().unwrap_or_default();
    assert_eq!(start["title"], "Geprüft");
    let store = json!({ "space_id": board.space.id, "spec": start, "origin": "builder" });
    let (status, copy) = doors::rest(&app, &board.editor, command("bi_platform.dashboards.store"), &store).await;
    assert_eq!((status, copy["certified"].clone()), (201, json!(false)), "{copy}");
    let save = json!({ "dashboard_id": copy["id"], "spec": serde_json::from_str::<Value>(&spec("Kopie")).unwrap(), "origin": "builder" });
    let (status, body) = doors::rest(&app, &board.editor, command("bi_platform.dashboards.save"), &save).await;
    assert_eq!(status, 201, "{body}");
}

#[laravel::test]
async fn importing_again_adds_a_version_only_for_a_changed_file(app: Application) {
    let board = board().await;
    let first = import(&board, "katalog/tickets.json", &spec("Eins")).await;
    let again = import(&board, "katalog/tickets.json", &spec("Eins")).await;
    assert_eq!(
        (again.dashboard_id, again.imported),
        (first.dashboard_id, Some(Imported::Unchanged))
    );
    let changed = import(&board, "katalog/tickets.json", &spec("Zwei")).await;
    assert_eq!(
        (changed.dashboard_id, changed.imported),
        (first.dashboard_id, Some(Imported::Updated))
    );
    let input = json!({ "dashboard_id": first.dashboard_id });
    let (_, history) = doors::rest(&app, &board.editor, command("bi_platform.dashboards.history"), &input).await;
    let origins: Vec<Value> = history["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| version["origin"].clone())
        .collect();
    assert_eq!(origins, [json!("file"), json!("file")]);

    let nowhere = import(&board, "gibt-es-nicht/tickets.json", &spec("Eins")).await;
    assert!(
        nowhere
            .problem
            .is_some_and(|problem| problem.contains("no single space"))
    );
    let broken = import(&board, "katalog/kaputt.json", r#"{"spec":"ulb-dashboard/1"}"#).await;
    assert_eq!(broken.dashboard_id, None);
    assert!(
        broken
            .problem
            .is_some_and(|problem| problem.starts_with("katalog/kaputt.json: "))
    );
}

#[laravel::test]
async fn the_import_command_needs_an_author_and_imports_the_files_of_the_build(app: Application) {
    let board = board().await;
    app.command_args(["bi:dashboards:import", "--author", "niemand@example.test"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("no active account");
    let disabled = board.editor.id;
    laravel::db::query!("UPDATE users SET disabled_at = now() WHERE id = {disabled}")
        .statement()
        .await
        .unwrap();
    app.command_args([
        "bi:dashboards:import",
        "--author",
        board.editor.email.to_uppercase().as_str(),
    ])
    .await
    .assert_exit_code(1)
    .assert_error_output_contains("no active account");
    laravel::db::query!("UPDATE users SET disabled_at = NULL WHERE id = {disabled}")
        .statement()
        .await
        .unwrap();
    let run = app
        .command_args(["bi:dashboards:import", "--author", board.editor.email.as_str()])
        .await;
    if certified::FILES.is_empty() {
        run.assert_successful().assert_error_output_contains("No files");
    } else {
        run.assert_successful();
    }
}
