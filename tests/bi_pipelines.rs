//! Bundle `bi-platform`, slice #421 (PIPE-03, PIPE-09, PIPE-10): pipelines
//! stored with append-only versions, saved only within the author's
//! clearance, shown only to who may see every source of every version.
//! Hidden and missing pipelines answer the same on REST and MCP.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::zone::data_access::{READ_V2, READ_V3};

const VIEW: &str = app::bundles::bi_platform::pipelines::VIEW;
const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;

struct Org {
    root: OrgUnit,
    teams: [OrgUnit; 2],
}

async fn unit(parent: Option<&OrgUnit>, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: name,
        label: name,
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .unwrap()
}

async fn org() -> Org {
    let root = unit(None, "wurzel").await;
    let first = unit(Some(&root), "team-a").await;
    let second = unit(Some(&root), "team-b").await;
    Org {
        root,
        teams: [first, second],
    }
}

/// A member of the root holding `keys` there.
async fn person(org: &Org, keys: &[&str]) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: org.root.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if !keys.is_empty() {
        let role = create!(Role {
            org_unit_id: org.root.id,
            name: format!("rolle_{}", user.id)
        })
        .await
        .unwrap();
        for key in keys {
            create!(RolePermission {
                role_id: role.id,
                permission: *key
            })
            .await
            .unwrap();
        }
        create!(RoleAssignment {
            role_id: role.id,
            user_id: user.id,
            org_unit_id: org.root.id
        })
        .await
        .unwrap();
    }
    user
}

/// Stores the data class and owning team of service `reference`.
async fn service(reference: &str, class: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(class));
    values.insert("confidentiality_code".to_owned(), json!("V1"));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .unwrap();
}

/// A valid pipeline file with `key`, `title` and one source reading `services`.
fn file(key: &str, title: &str, services: &[&str]) -> String {
    let list = services
        .iter()
        .map(|service| format!("\"{service}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\"\"\"A test pipeline.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"{key}\", title=\"{title}\")\n\n\n\
         @source(api=\"/api/tickets\", services=[{list}])\ndef bronze_{key}(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_{key}(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_{key}}}\n        \"\"\"\n"
    )
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// A read through both doors; they must answer alike.
async fn read(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "{name}: REST and MCP alike");
    }
    rest
}

async fn import(app: &Application, user: &User, text: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("bi_platform.pipelines.import"),
        &json!({ "file": text }),
    )
    .await
}

async fn listed(app: &Application, user: &User) -> Vec<String> {
    let (status, body) = read(app, user, "bi_platform.pipelines.index", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn a_file_is_imported_versioned_and_exported_on_both_doors_req_pipe_03_3_b509(app: Application) {
    let org = org().await;
    service("component:default/opac", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let text = std::fs::read_to_string("bi/pipelines/opac_tickets.py").unwrap();
    let (status, body) = import(&app, &author, &text).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (body["key"].as_str(), body["version"].as_i64()),
        (Some("opac_tickets"), Some(1))
    );
    assert_eq!(body["file"], text, "the demo file is canonical already");

    // A file written by hand comes back canonical, as version 2, via MCP.
    let changed = text.replace("title=\"OPAC tickets per day\"", "title='OPAC-Tickets je Tag'");
    let (status, body) = doors::tool(
        &app,
        &author,
        command("bi_platform.pipelines.import"),
        &json!({ "file": changed }),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["version"], 2);
    let canonical = text.replace("OPAC tickets per day", "OPAC-Tickets je Tag");

    let (status, body) = read(
        &app,
        &author,
        "bi_platform.pipelines.export",
        &json!({ "key": "opac_tickets" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (body["version"].as_i64(), body["file"].as_str()),
        (Some(2), Some(canonical.as_str()))
    );
    assert_eq!(body["spec"]["format"], "ulb-pipeline/1");
    let (_, first) = read(
        &app,
        &author,
        "bi_platform.pipelines.export",
        &json!({ "key": "opac_tickets", "version": 1 }),
    )
    .await;
    assert_eq!(first["file"], text);
    let (status, _) = read(
        &app,
        &author,
        "bi_platform.pipelines.export",
        &json!({ "key": "opac_tickets", "version": 3 }),
    )
    .await;
    assert_eq!(status, 404);

    let (_, history) = read(
        &app,
        &author,
        "bi_platform.pipelines.versions",
        &json!({ "key": "opac_tickets" }),
    )
    .await;
    let numbers: Vec<i64> = history["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["number"].as_i64().unwrap())
        .collect();
    assert_eq!(numbers, [2, 1], "newest first");
    assert_eq!(history["versions"][0]["title"], "OPAC-Tickets je Tag");
    let (_, shown) = read(
        &app,
        &author,
        "bi_platform.pipelines.show",
        &json!({ "key": "opac_tickets" }),
    )
    .await;
    assert_eq!(
        (
            shown["version"].as_i64(),
            shown["class"].as_str(),
            shown["schedule"].as_str()
        ),
        (Some(2), Some("V1"), Some("@daily"))
    );
}

#[laravel::test]
async fn a_refused_file_names_each_problem_with_its_line(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    let broken = file("broken", "Kaputt", &["component:default/opac"]).replace("SELECT count(*)", "DELETE count(*)");
    let (status, body) = import(&app, &author, &broken).await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("line 12"), "{body}");
    let (status, _) = import(&app, &author, "import os\n").await;
    assert_eq!(status, 422);
    assert_eq!(listed(&app, &author).await, Vec::<String>::new(), "nothing saved");
}

/// Every combination of a source's class and the author's clearance: a
/// version is saved only within the clearance, never with V3 in zone N (P2).
#[laravel::test]
async fn saving_needs_the_clearance_for_every_source_req_pipe_09_2_7787(app: Application) {
    let org = org().await;
    for class in ["V1", "V2", "V3"] {
        service(
            &format!("component:default/s-{}", class.to_lowercase()),
            class,
            &org.teams[0],
        )
        .await;
    }
    let authors = [
        ("V1", person(&org, &[AUTHOR]).await),
        ("V2", person(&org, &[AUTHOR, READ_V2]).await),
        ("V3", person(&org, &[AUTHOR, READ_V3]).await),
    ];
    for (clearance, author) in &authors {
        for class in ["V1", "V2", "V3"] {
            let key = format!("p_{}_{}", clearance.to_lowercase(), class.to_lowercase());
            let source = format!("component:default/s-{}", class.to_lowercase());
            let expected = class != "V3" && class <= *clearance;
            let mut services = vec![source.as_str()];
            if class != "V1" {
                services.push("component:default/s-v1");
            }
            let (status, body) = import(&app, author, &file(&key, "Test", &services)).await;
            assert_eq!(
                status == 201,
                expected,
                "{clearance} saving a {class} source: {status} {body}"
            );
            if !expected {
                assert_eq!(status, 403, "{body}");
            }
        }
    }
    let viewer = person(&org, &[VIEW]).await;
    let author_v2 = &authors[1].1;
    assert_eq!(
        import(&app, &viewer, &file("viewer", "Test", &["component:default/s-v1"]))
            .await
            .0,
        403,
        "view is not author"
    );
    // A service not in the catalog counts as V2 of the root (#370): a V1
    // author may not save it, a V2 author on the root may.
    let unknown = file("unknown", "Test", &["component:default/nowhere"]);
    assert_eq!(import(&app, &authors[0].1, &unknown).await.0, 403);
    assert_eq!(import(&app, author_v2, &unknown).await.0, 201);
}

#[laravel::test]
async fn hidden_and_missing_pipelines_answer_alike_req_pipe_09_3_3373(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    assert_eq!(
        import(&app, &author, &file("open", "Offen", &["component:default/open"]))
            .await
            .0,
        201
    );
    assert_eq!(
        import(
            &app,
            &author,
            &file("closed", "Geschlossen", &["component:default/team-b"])
        )
        .await
        .0,
        201
    );
    // Version 2 drops the V2 source; version 1 still holds it.
    assert_eq!(
        import(&app, &author, &file("dropped", "Alt", &["component:default/team-b"]))
            .await
            .0,
        201
    );
    assert_eq!(
        import(&app, &author, &file("dropped", "Neu", &["component:default/open"]))
            .await
            .0,
        201
    );

    let viewer = person(&org, &[VIEW]).await;
    let nobody = person(&org, &[]).await;
    assert_eq!(listed(&app, &author).await, ["closed", "dropped", "open"]);
    assert_eq!(listed(&app, &viewer).await, ["open"], "every version counts");
    assert_eq!(
        listed(&app, &nobody).await,
        Vec::<String>::new(),
        "the view key is needed"
    );
    for command in [
        "bi_platform.pipelines.show",
        "bi_platform.pipelines.export",
        "bi_platform.pipelines.versions",
    ] {
        for (user, key, status) in [
            (&viewer, "open", 200),
            (&viewer, "closed", 404),
            (&viewer, "dropped", 404),
            (&viewer, "missing", 404),
            (&nobody, "open", 404),
            (&author, "closed", 200),
        ] {
            let (got, body) = read(&app, user, command, &json!({ "key": key })).await;
            assert_eq!(got, status, "{command} {key}: {body}");
        }
    }
    // An author who may not see a pipeline cannot overwrite it either, and
    // learns no more than from a missing one.
    let other = person(&org, &[AUTHOR]).await;
    let (status, _) = import(&app, &other, &file("closed", "Gekapert", &["component:default/open"])).await;
    assert_eq!(status, 404);
}

#[laravel::test]
async fn versions_are_never_changed_or_deleted_req_pipe_10_3_f55a(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    assert_eq!(
        import(&app, &author, &file("kept", "Bleibt", &["component:default/open"]))
            .await
            .0,
        201
    );
    for statement in [
        "UPDATE bi_pipeline_versions SET text = 'x'",
        "DELETE FROM bi_pipeline_versions",
        "TRUNCATE bi_pipeline_versions CASCADE",
    ] {
        let result = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await).await;
        let error = result.expect_err("refused");
        assert!(error.to_string().contains("append-only"), "{statement}: {error}");
    }
    let (_, history) = read(
        &app,
        &author,
        "bi_platform.pipelines.versions",
        &json!({ "key": "kept" }),
    )
    .await;
    assert_eq!(history["versions"].as_array().unwrap().len(), 1);
}
