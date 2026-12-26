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
const DEPLOY: &str = app::bundles::bi_platform::deploy::DEPLOY;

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
         @source(api=\"{api}\", services=[{list}])\ndef bronze_{key}(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_{key}(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_{key}}}\n        \"\"\"\n",
        api = catalog_api(services[0])
    )
}

/// The catalog path that answers the data of `service` (#604).
fn catalog_api(service: &str) -> String {
    format!("/api/catalog/{}", service.replacen(':', "/", 1))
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
        // The demo loads the caller's tickets, V2 rows whatever the V1
        // service says (#604).
        (Some(2), Some("V2"), Some("@daily"))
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

async fn deploy(app: &Application, user: &User, key: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("bi_platform.pipelines.deploy"),
        &json!({ "key": key, "version": latest_number(key).await.unwrap_or(1) }),
    )
    .await
}

/// The number of the latest version of `key`, read from the database (a
/// deploy names the version the reviewer saw, #866).
async fn latest_number(key: &str) -> Option<i64> {
    db::query!(
        "SELECT max(v.number) FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
         WHERE p.key = {key}"
    )
    .scalar::<Option<i64>>()
    .await
    .expect("database")
    .flatten()
}

async fn deployed(app: &Application, user: &User) -> Value {
    let (status, body) = read(app, user, "bi_platform.pipelines.deployed", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["pipelines"].clone()
}

/// Airflow reads only deployed versions, and a version is deployed only by
/// a second person who may see the pipeline (four eyes, P5).
#[laravel::test]
async fn a_version_reaches_airflow_only_after_a_second_person_deploys_it_req_pipe_10_2_a50e(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let author = person(&org, &[AUTHOR, DEPLOY]).await;
    let second = person(&org, &[AUTHOR, DEPLOY, READ_V2]).await;
    let airflow = person(&org, &[VIEW]).await;
    let author_only = person(&org, &[AUTHOR, READ_V2]).await;
    assert_eq!(
        import(&app, &author, &file("daily", "Täglich", &["component:default/open"]))
            .await
            .0,
        201
    );
    assert_eq!(deployed(&app, &airflow).await, json!([]), "saved is not deployed");
    let (status, body) = deploy(&app, &author, "daily").await;
    assert_eq!(status, 403, "the author deploys no own version: {body}");
    assert_eq!(deploy(&app, &airflow, "daily").await.0, 403, "view is not deploy");
    assert_eq!(deploy(&app, &author_only, "daily").await.0, 403, "author is not deploy");
    assert_eq!(deploy(&app, &second, "missing").await.0, 404);
    let (status, body) = deploy(&app, &second, "daily").await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (body["key"].as_str(), body["version"].as_i64()),
        (Some("daily"), Some(1))
    );
    let now = laravel::now().timestamp().as_second();
    let at = body["deployed_at"].as_i64().unwrap();
    assert!((now - 60..=now + 60).contains(&at), "deployed at {at}, now {now}");

    let listed = deployed(&app, &airflow).await;
    assert_eq!(listed[0]["key"], "daily");
    assert_eq!(listed[0]["version"], 1);
    assert_eq!(listed[0]["spec"]["format"], "ulb-pipeline/1");
    assert_eq!(
        listed[0]["targets"],
        json!([
            { "node": "bronze_daily", "schema": "bronze", "table": "daily" },
            { "node": "gold_daily", "schema": "gold_v1", "table": "daily" },
        ])
    );

    // A new version stays undeployed until a second person deploys it.
    assert_eq!(
        import(&app, &author, &file("daily", "Neu", &["component:default/open"]))
            .await
            .0,
        201
    );
    assert_eq!(deployed(&app, &airflow).await[0]["version"], 1);
    assert_eq!(deploy(&app, &second, "daily").await.0, 201);
    assert_eq!(deployed(&app, &airflow).await[0]["version"], 2);
    // An older version is deployed by its number, a missing one is not.
    let (status, body) = doors::tool(
        &app,
        &second,
        command("bi_platform.pipelines.deploy"),
        &json!({ "key": "daily", "version": 1 }),
    )
    .await;
    assert_eq!((status, body["version"].as_i64()), (201, Some(1)), "{body}");
    assert_eq!(deployed(&app, &airflow).await[0]["version"], 1);
    let (status, _) = doors::rest(
        &app,
        &second,
        command("bi_platform.pipelines.deploy"),
        &json!({ "key": "daily", "version": 9 }),
    )
    .await;
    assert_eq!(status, 404);

    // A V2 pipeline is deployed, but a V1 account neither deploys nor sees it.
    assert_eq!(
        import(&app, &second, &file("closed", "Zu", &["component:default/team-b"]))
            .await
            .0,
        201
    );
    assert_eq!(
        deploy(&app, &author, "closed").await.0,
        404,
        "hidden answers like missing"
    );
    // The function itself hides it too, not only the door's space check.
    let direct = app::bundles::bi_platform::deploy::deploy(author.id, "closed", None).await;
    assert_eq!(
        direct.map(|d| d.version).map_err(|e| e.to_string()),
        Err(laravel::abort(404).to_string())
    );
    let v2_reader = person(&org, &[AUTHOR, DEPLOY, READ_V2]).await;
    assert_eq!(deploy(&app, &v2_reader, "closed").await.0, 201);
    let keys = |list: Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|p| p["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(keys(deployed(&app, &airflow).await), ["daily"]);
    assert_eq!(keys(deployed(&app, &v2_reader).await), ["closed", "daily"]);
    let nobody = person(&org, &[]).await;
    assert_eq!(deployed(&app, &nobody).await, json!([]), "the view key is needed");
}

/// The deployed pipelines stay one graph: a table that another deployed
/// pipeline writes is refused (P8), and nothing changes.
#[laravel::test]
async fn a_table_written_by_another_deployed_pipeline_is_refused(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[DEPLOY]).await;
    assert_eq!(
        import(&app, &author, &file("first", "Erste", &["component:default/open"]))
            .await
            .0,
        201
    );
    let clash = file("clash", "Gleicher Name", &["component:default/open"])
        .replace("bronze_clash", "bronze_first")
        .replace("gold_clash", "gold_first");
    let (status, body) = import(&app, &author, &clash).await;
    assert_eq!(status, 201, "saving alone is fine: {body}");
    assert_eq!(deploy(&app, &second, "first").await.0, 201);
    let (status, body) = deploy(&app, &second, "clash").await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("written by two pipelines"), "{body}");
    let keys: Vec<Value> = deployed(&app, &second)
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].clone())
        .collect();
    assert_eq!(keys, [json!("first")]);
    // Deploying the first pipeline again is no clash with itself.
    assert_eq!(deploy(&app, &second, "first").await.0, 201);
}

#[laravel::test]
async fn deployments_are_never_changed_or_deleted(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[DEPLOY]).await;
    assert_eq!(
        import(&app, &author, &file("kept", "Bleibt", &["component:default/open"]))
            .await
            .0,
        201
    );
    assert_eq!(deploy(&app, &second, "kept").await.0, 201);
    for statement in [
        "UPDATE bi_pipeline_deployments SET deployed_by = deployed_by",
        "DELETE FROM bi_pipeline_deployments",
        "TRUNCATE bi_pipeline_deployments CASCADE",
    ] {
        let result = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await).await;
        let error = result.expect_err("refused");
        assert!(error.to_string().contains("append-only"), "{statement}: {error}");
    }
}

/// Python nodes wait for the isolated runner (#423): saved, never deployed.
#[laravel::test]
async fn a_pipeline_with_a_python_node_is_not_deployed_yet(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR, app::bundles::bi_platform::pipelines::PYTHON]).await;
    let second = person(&org, &[DEPLOY]).await;
    let text = file("snake", "Python", &["component:default/open"]).replace("source, sql", "python, source, sql")
        + "\n\n@python(layer=\"gold\")\ndef gold_rows(bronze_snake):\n    \"\"\"Rows.\"\"\"\n    return list(bronze_snake)\n";
    let (status, body) = import(&app, &author, &text).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = deploy(&app, &second, "snake").await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("#423"), "{body}");
    assert_eq!(deployed(&app, &second).await, json!([]));
}

/// Four eyes count every version since the last deployed one (#866): a
/// colleague's new title does not make the first author's file reviewed.
#[laravel::test]
async fn four_eyes_count_per_version(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let first = person(&org, &[AUTHOR, DEPLOY]).await;
    let second = person(&org, &[AUTHOR, DEPLOY]).await;
    let text = file("shared", "Gemeinsam", &["component:default/open"]);
    assert_eq!(import(&app, &first, &text).await.0, 201);
    assert_eq!(import(&app, &second, &text.replace("Gemeinsam", "Zwei")).await.0, 201);
    assert_eq!(deploy(&app, &second, "shared").await.0, 403, "second saved version 2");
    assert_eq!(
        deploy(&app, &first, "shared").await.0,
        403,
        "first wrote version 1, which nobody reviewed yet"
    );
    let one = json!({ "key": "shared", "version": 1 });
    let command = command("bi_platform.pipelines.deploy");
    assert_eq!(doors::rest(&app, &first, command, &one).await.0, 403);
    assert_eq!(doors::rest(&app, &second, command, &one).await.0, 201);
    assert_eq!(
        deploy(&app, &first, "shared").await.0,
        201,
        "version 1 is reviewed, first may deploy second's version 2"
    );
}

/// A pipeline that reads another pipeline's table needs the clearance for
/// the services upstream of it too (P2); an input the deployer may not see
/// answers like one nobody writes (P9), and `deployed` hides the reader.
#[laravel::test]
async fn an_input_from_a_hidden_pipeline_answers_like_a_missing_one(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let v1 = person(&org, &[DEPLOY, VIEW]).await;
    let v2 = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    assert_eq!(
        import(&app, &author, &file("upper", "Oben", &["component:default/team-b"]))
            .await
            .0,
        201
    );
    assert_eq!(deploy(&app, &v2, "upper").await.0, 201);
    let reads = |key: &str, input: &str| {
        file(key, "Unten", &["component:default/open"])
            .replace(
                &format!("def gold_{key}(bronze_{key}):"),
                &format!("def gold_{key}(bronze_{key}, {input}):"),
            )
            .replace(
                &format!("FROM {{bronze_{key}}}"),
                &format!("FROM {{bronze_{key}}}, {{{input}}}"),
            )
    };
    for (key, input) in [("lower", "gold_upper"), ("lonely", "gold_nowhere")] {
        let (status, body) = import(&app, &author, &reads(key, input)).await;
        assert_eq!(status, 201, "{body}");
    }
    let (status, hidden) = deploy(&app, &v1, "lower").await;
    assert_eq!(status, 422, "{hidden}");
    let (status, missing) = deploy(&app, &v1, "lonely").await;
    assert_eq!(status, 422, "{missing}");
    assert_eq!(
        hidden.to_string().replace("lower", "x").replace("gold_upper", "y"),
        missing.to_string().replace("lonely", "x").replace("gold_nowhere", "y"),
        "hidden and missing inputs answer alike"
    );
    assert!(!hidden.to_string().contains("team-b"), "{hidden}");
    assert_eq!(deploy(&app, &v2, "lower").await.0, 201);
    let keys = |list: Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|p| p["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        keys(deployed(&app, &v1).await),
        Vec::<String>::new(),
        "lower reads V2 upstream"
    );
    assert_eq!(keys(deployed(&app, &v2).await), ["lower", "upper"]);
}

/// One deployed pipeline that no longer fits the graph (its service rose
/// to V4) is left out with what reads it; the others keep running and new
/// deploys still work.
#[laravel::test]
async fn one_broken_pipeline_never_stops_the_others(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/gone", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let deployer = person(&org, &[DEPLOY, VIEW]).await;
    for (key, source) in [("kept", "open"), ("broken", "gone"), ("later", "open")] {
        let text = file(key, "Test", &[&format!("component:default/{source}")]);
        assert_eq!(import(&app, &author, &text).await.0, 201);
    }
    let reader = file("reader", "Liest", &["component:default/open"])
        .replace(
            "def gold_reader(bronze_reader):",
            "def gold_reader(bronze_reader, gold_broken):",
        )
        .replace("FROM {bronze_reader}", "FROM {bronze_reader}, {gold_broken}");
    assert_eq!(import(&app, &author, &reader).await.0, 201);
    for key in ["kept", "broken", "reader"] {
        assert_eq!(deploy(&app, &deployer, key).await.0, 201, "{key}");
    }
    service("component:default/gone", "V4", &org.teams[0]).await;
    let listed = |list: Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|p| p["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        listed(deployed(&app, &deployer).await),
        ["kept"],
        "broken and its reader are left out"
    );
    let (status, body) = deploy(&app, &deployer, "later").await;
    assert_eq!(status, 201, "{body}");
    // The node names of a left-out pipeline stay taken (P8).
    let twin = file("twin", "Zwilling", &["component:default/open"])
        .replace("bronze_twin", "bronze_broken")
        .replace("gold_twin", "gold_broken");
    assert_eq!(import(&app, &author, &twin).await.0, 201);
    let (status, body) = deploy(&app, &deployer, "twin").await;
    assert_eq!(status, 422, "{body}");
    service("component:default/gone", "V1", &org.teams[0]).await;
    assert_eq!(
        listed(deployed(&app, &deployer).await),
        ["broken", "kept", "later", "reader"]
    );
}

/// A second problem in the same version tells a hidden input from a
/// missing one no more than the input alone (P9).
#[laravel::test]
async fn a_second_problem_does_not_tell_hidden_from_missing(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let v1 = person(&org, &[DEPLOY]).await;
    let v2 = person(&org, &[DEPLOY, READ_V2]).await;
    for key in ["upper", "taken"] {
        let source = if key == "upper" { "team-b" } else { "open" };
        let text = file(key, "Oben", &[&format!("component:default/{source}")]);
        assert_eq!(import(&app, &author, &text).await.0, 201);
        assert_eq!(deploy(&app, &v2, key).await.0, 201);
    }
    let reads = |key: &str, input: &str| {
        file(key, "Unten", &["component:default/open"])
            .replace(
                &format!("def gold_{key}(bronze_{key}):"),
                &format!("def gold_{key}(bronze_{key}, {input}):"),
            )
            .replace(
                &format!("FROM {{bronze_{key}}}"),
                &format!("FROM {{bronze_{key}}}, {{{input}}}"),
            )
            + "\n\n@source(api=\"/api/catalog/component/default/open\", services=[\"component:default/open\"])\ndef bronze_taken(): ...\n"
    };
    for (key, input) in [("lower", "gold_upper"), ("lonely", "gold_nowhere")] {
        let (status, body) = import(&app, &author, &reads(key, input)).await;
        assert_eq!(status, 201, "{body}");
    }
    let (status, hidden) = deploy(&app, &v1, "lower").await;
    assert_eq!(status, 422, "{hidden}");
    let (status, missing) = deploy(&app, &v1, "lonely").await;
    assert_eq!(status, 422, "{missing}");
    assert_eq!(
        hidden.to_string().replace("lower", "x").replace("gold_upper", "y"),
        missing.to_string().replace("lonely", "x").replace("gold_nowhere", "y"),
    );
    assert!(
        hidden.to_string().contains("bronze_taken"),
        "the visible clash is named: {hidden}"
    );
}

/// A new version that drops a node a hidden pipeline reads is refused with
/// a message that names nothing of the hidden pipeline.
#[laravel::test]
async fn a_refusal_names_no_node_of_a_hidden_pipeline(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/secret", "V2", &org.teams[1]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let v2 = person(&org, &[DEPLOY]).await;
    let v3 = person(&org, &[DEPLOY, READ_V2]).await;
    let upper = file("upper", "Oben", &["component:default/open"]);
    assert_eq!(import(&app, &author, &upper).await.0, 201);
    assert_eq!(deploy(&app, &v2, "upper").await.0, 201);
    let hidden = file("hiddenreader", "Verborgen", &["component:default/secret"])
        .replace(
            "def gold_hiddenreader(bronze_hiddenreader):",
            "def gold_hiddenreader(bronze_hiddenreader, gold_upper):",
        )
        .replace("FROM {bronze_hiddenreader}", "FROM {bronze_hiddenreader}, {gold_upper}");
    assert_eq!(import(&app, &author, &hidden).await.0, 201);
    assert_eq!(deploy(&app, &v3, "hiddenreader").await.0, 201);
    assert_eq!(
        import(&app, &author, &upper.replace("gold_upper", "gold_upper_neu"))
            .await
            .0,
        201
    );
    let (status, body) = deploy(&app, &v2, "upper").await;
    assert_eq!(status, 422, "{body}");
    assert!(!body.to_string().contains("hiddenreader"), "{body}");
    assert!(body.to_string().contains("does not fit"), "{body}");
}

/// A pipeline whose older version read a service above the deployer's
/// clearance stays hidden after it dropped it, and so does every pipeline
/// reading from it: inputs from it answer like missing ones (P2, P9).
#[laravel::test]
async fn an_older_version_upstream_keeps_its_readers_hidden(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/team-b", "V2", &org.teams[1]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let v1 = person(&org, &[DEPLOY, VIEW]).await;
    let v2 = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let first = file("former", "Früher", &["component:default/team-b"]);
    assert_eq!(import(&app, &author, &first).await.0, 201);
    let now = file("former", "Jetzt", &["component:default/open"]);
    assert_eq!(import(&app, &author, &now).await.0, 201);
    assert_eq!(deploy(&app, &v2, "former").await.0, 201);
    let reads = |key: &str, input: &str| {
        file(key, "Liest", &["component:default/open"])
            .replace(
                &format!("def gold_{key}(bronze_{key}):"),
                &format!("def gold_{key}(bronze_{key}, {input}):"),
            )
            .replace(
                &format!("FROM {{bronze_{key}}}"),
                &format!("FROM {{bronze_{key}}}, {{{input}}}"),
            )
    };
    for (key, input) in [("reader", "gold_former"), ("lonely", "gold_nowhere")] {
        assert_eq!(import(&app, &author, &reads(key, input)).await.0, 201);
    }
    let (status, hidden) = deploy(&app, &v1, "reader").await;
    let (_, missing) = deploy(&app, &v1, "lonely").await;
    assert_eq!(status, 422, "{hidden}");
    assert_eq!(
        hidden.to_string().replace("reader", "x").replace("gold_former", "y"),
        missing.to_string().replace("lonely", "x").replace("gold_nowhere", "y"),
    );
    assert_eq!(deploy(&app, &v2, "reader").await.0, 201);
    assert_eq!(deployed(&app, &v1).await, json!([]), "neither former nor its reader");
    assert_eq!(deployed(&app, &v2).await.as_array().unwrap().len(), 2);
}

/// The DAG factory's plan (`bi/dags/ulb_plan.py`) runs every deployed
/// pipeline from the platform's list: on plain PostgreSQL the demo
/// pipeline fills its gold table in the schema of its class, and on the
/// warehouse only bronze and silver are DuckLake tables (B4). The script
/// runs in a second session inside a transaction that is rolled back.
#[laravel::test]
async fn the_dag_factory_fills_the_gold_table_of_the_class_req_pipe_06_2_01ce(app: Application) {
    use laravel::db::sqlx::Connection as _;
    let org = org().await;
    service("component:default/opac", "V2", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let text = std::fs::read_to_string("bi/pipelines/opac_tickets.py").unwrap();
    assert_eq!(import(&app, &author, &text).await.0, 201);
    assert_eq!(deploy(&app, &second, "opac_tickets").await.0, 201);
    let list = deployed(&app, &second).await;
    let path = std::env::temp_dir().join(format!("ulb-deployed-{}.json", std::process::id()));
    std::fs::write(&path, list.to_string()).unwrap();
    let plan = |extra: &[&str]| {
        let out = std::process::Command::new("python3")
            .args(["-I", "-B", "bi/dags/ulb_plan.py", path.to_str().unwrap()])
            .args(extra)
            .output()
            .expect("python3 runs");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let warehouse = plan(&[]);
    assert!(
        warehouse.contains("CREATE TABLE bronze.tickets (doc json NOT NULL) USING ducklake;"),
        "{warehouse}"
    );
    assert!(
        warehouse.contains("CREATE TABLE gold_v2.opac_tickets_per_day AS"),
        "gold stays a heap table: {warehouse}"
    );
    let sql = plan(&["--plain", "--fixtures", "bi/pipelines/fixtures/opac_tickets"]);
    std::fs::remove_file(&path).unwrap();
    assert!(!sql.contains("ducklake"), "{sql}");

    let database: String = db::query!("SELECT current_database()").scalar().await.unwrap().unwrap();
    let config = laravel::config();
    let laravel::config::database::Source::Url(url) = &config.database.connections[&config.database.default].source
    else {
        panic!("the test database is configured by URL");
    };
    let options: db::sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let mut session = db::sqlx::postgres::PgConnection::connect_with(&options.database(&database))
        .await
        .unwrap();
    let mut tx = session.begin().await.unwrap();
    db::sqlx::raw_sql(db::sqlx::AssertSqlSafe(sql))
        .execute(&mut *tx)
        .await
        .expect("the plan runs");
    let rows: Vec<(String, String, String, i64)> = db::sqlx::query_as(
        "SELECT day::text, state, channel, ticket_count FROM gold_v2.opac_tickets_per_day ORDER BY day, state, channel",
    )
    .fetch_all(&mut *tx)
    .await
    .expect("the gold table of class V2");
    tx.rollback().await.unwrap();
    let expected: Vec<(String, String, String, i64)> = [
        ("2026-12-14", "closed", "portal", 1),
        ("2026-12-14", "open", "mail", 2),
        ("2026-12-15", "open", "portal", 1),
    ]
    .iter()
    .map(|(d, s, c, n)| ((*d).to_owned(), (*s).to_owned(), (*c).to_owned(), *n))
    .collect();
    assert_eq!(rows, expected);
}

/// The factory runs a query as the warehouse's pipeline login, which holds
/// the server's file roles: a query calling a function off the allowlist,
/// or naming a keyword that writes, is refused before it is saved (P4,
/// #376 review).
#[laravel::test]
async fn a_query_reaching_files_settings_or_writes_is_refused_before_saving(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR]).await;
    let clean = file("reach", "Greift zu", &["component:default/opac"]);
    for (call, name) in [
        ("pg_read_file('/etc/passwd')", "pg_read_file"),
        ("pg_catalog.lo_export(1, '/tmp/x')", "pg_catalog"),
        ("('/etc/hostname'::text).lo_export", "field"),
        ("set_config('role', 'none', false)", "set_config"),
        ("1 INTO TABLE x", "into"),
    ] {
        let text = clean.replace("count(*)", call);
        assert_ne!(text, clean);
        let (status, body) = import(&app, &author, &text).await;
        assert_eq!(status, 422, "{call}: {body}");
        assert!(body.to_string().contains(name), "{body}");
    }
    assert_eq!(listed(&app, &author).await, Vec::<String>::new(), "nothing saved");
}

/// The BI smoke test (`tests/bi/smoke.sh`) runs the factory's plan of the
/// demo pipeline on the real warehouse from `tests/bi/deployed-demo.json`:
/// that file is exactly what the platform lists once the demo pipeline is
/// deployed, so the smoke test checks what Airflow would run.
#[laravel::test]
async fn the_smoke_tests_list_of_deployed_pipelines_is_the_platforms(app: Application) {
    let org = org().await;
    service("component:default/opac", "V2", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let text = std::fs::read_to_string("bi/pipelines/opac_tickets.py").unwrap();
    assert_eq!(import(&app, &author, &text).await.0, 201);
    assert_eq!(deploy(&app, &second, "opac_tickets").await.0, 201);
    let list = deployed(&app, &second).await;
    let path = "tests/bi/deployed-demo.json";
    if std::env::var("DEMO_ROWS").as_deref() == Ok("write") {
        std::fs::write(path, serde_json::to_string_pretty(&list).unwrap() + "\n").unwrap();
    }
    let pinned: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(
        list, pinned,
        "run with DEMO_ROWS=write, then `npx vp check --fix`, to update {path}"
    );
}

/// The warehouse's layers as `docker/bi/initdb.sh` creates them: its
/// block run in the database `warehouse`.
fn layers_sql() -> String {
    let text = std::fs::read_to_string("docker/bi/initdb.sh").unwrap();
    let head = "-d warehouse <<'SQL'\n";
    let start = text.find(head).expect("the layer block of initdb.sh") + head.len();
    let end = text[start..].find("\nSQL\n").expect("its end");
    text[start..start + end].to_owned()
}

/// The factory's script for `list` on plain PostgreSQL with the demo's
/// records (`bi/dags/ulb_plan.py --plain`): every pipeline, then the sweep.
fn plan_script(list: &Value) -> String {
    let path = std::env::temp_dir().join(format!(
        "ulb-plan-{}-{:?}.json",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&path, list.to_string()).unwrap();
    let out = std::process::Command::new("python3")
        .args(["-I", "-B", "bi/dags/ulb_plan.py", path.to_str().unwrap()])
        .args(["--plain", "--fixtures", "bi/pipelines/fixtures/opac_tickets"])
        .output()
        .expect("python3 runs");
    std::fs::remove_file(&path).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// A warehouse of its own: a fresh database with the layers and logins of
/// `initdb.sh` (the logins without password, in a transaction that is
/// rolled back, since roles belong to the whole server).
struct Lake {
    server: db::sqlx::postgres::PgConnection,
    session: Option<db::sqlx::postgres::PgConnection>,
    name: String,
}

impl Lake {
    async fn open() -> Self {
        use laravel::db::sqlx::Connection as _;
        let config = laravel::config();
        let laravel::config::database::Source::Url(url) = &config.database.connections[&config.database.default].source
        else {
            panic!("the test database is configured by URL");
        };
        let options: db::sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let mut server = db::sqlx::postgres::PgConnection::connect_with(&options).await.unwrap();
        // Left by a failed run of an earlier process: tests of this binary
        // share its process id.
        let left: Vec<String> = db::sqlx::query_scalar(
            "SELECT datname FROM pg_database WHERE datname LIKE 'bi\\_lake\\_%' AND datname NOT LIKE $1",
        )
        .bind(format!("bi\\_lake\\_{}\\_%", std::process::id()))
        .fetch_all(&mut server)
        .await
        .unwrap();
        for old in left {
            Self::exec(&mut server, &format!("DROP DATABASE IF EXISTS \"{old}\" WITH (FORCE)")).await;
        }
        let name = format!("bi_lake_{}_{}", std::process::id(), rand_suffix());
        Self::exec(&mut server, &format!("CREATE DATABASE {name}")).await;
        let mut session = db::sqlx::postgres::PgConnection::connect_with(&options.database(&name))
            .await
            .unwrap();
        Self::exec(
            &mut session,
            "BEGIN; DO $$ BEGIN \
               IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'bi_pipeline') THEN CREATE ROLE bi_pipeline; END IF; \
               IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'bi_read_v1') THEN CREATE ROLE bi_read_v1; END IF; \
               IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'bi_read_v2') THEN CREATE ROLE bi_read_v2; END IF; \
             END $$;",
        )
        .await;
        Self::exec(
            &mut session,
            &format!("GRANT CONNECT, CREATE ON DATABASE {name} TO bi_pipeline"),
        )
        .await;
        Self::exec(&mut session, &layers_sql()).await;
        Self {
            server,
            session: Some(session),
            name,
        }
    }

    async fn exec(connection: &mut db::sqlx::postgres::PgConnection, sql: &str) {
        db::sqlx::raw_sql(db::sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(connection)
            .await
            .unwrap_or_else(|error| panic!("{error}: {sql}"));
    }

    /// Runs `sql` as the server's administrator.
    async fn admin(&mut self, sql: &str) {
        Self::exec(self.session.as_mut().unwrap(), sql).await;
    }

    /// Runs `sql` as the pipeline login, as Airflow's tasks do.
    async fn run(&mut self, sql: &str) {
        let session = self.session.as_mut().unwrap();
        Self::exec(session, "SET ROLE bi_pipeline").await;
        Self::exec(session, sql).await;
        Self::exec(session, "RESET ROLE").await;
    }

    /// Every table, view or partition of a layer, as `schema.table`, sorted.
    async fn tables(&mut self) -> Vec<String> {
        self.objects("n.nspname IN ('bronze', 'silver') OR n.nspname ~ '^gold_v[0-9]+$'")
            .await
    }

    /// Every table, view or partition in the schemas `filter` selects.
    async fn objects(&mut self, filter: &str) -> Vec<String> {
        db::sqlx::query_scalar(db::sqlx::AssertSqlSafe(format!(
            "SELECT n.nspname || '.' || c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND ({filter}) ORDER BY 1"
        )))
        .fetch_all(self.session.as_mut().unwrap())
        .await
        .unwrap()
    }

    /// Whether `role` really reads `table`: an attempted read, not a
    /// privilege lookup (pg_ducklake skips the check, B4).
    async fn reads(&mut self, role: &str, table: &str) -> bool {
        let session = self.session.as_mut().unwrap();
        Self::exec(session, &format!("SAVEPOINT attempt; SET ROLE {role}")).await;
        let read = db::sqlx::raw_sql(db::sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .execute(&mut *session)
            .await
            .is_ok();
        Self::exec(session, "ROLLBACK TO SAVEPOINT attempt; RESET ROLE").await;
        read
    }

    async fn close(mut self) {
        let mut session = self.session.take().unwrap();
        Self::exec(&mut session, "ROLLBACK").await;
        drop(session);
        Self::exec(&mut self.server, &format!("DROP DATABASE {} WITH (FORCE)", self.name)).await;
    }
}

fn rand_suffix() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos()
}

/// Two deployed pipelines, one per class, planned by the factory: the
/// V1 pipeline of `file` and the demo pipeline (V2).
async fn two_classes(app: &Application, org: &Org) -> User {
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/opac", "V2", &org.teams[0]).await;
    let author = person(org, &[AUTHOR, READ_V2]).await;
    let second = person(org, &[DEPLOY, VIEW, READ_V2]).await;
    let demo = std::fs::read_to_string("bi/pipelines/opac_tickets.py").unwrap();
    for text in [demo, file("open_rows", "Offen", &["component:default/open"])] {
        assert_eq!(import(app, &author, &text).await.0, 201);
    }
    for key in ["opac_tickets", "open_rows"] {
        assert_eq!(deploy(app, &second, key).await.0, 201);
    }
    second
}

/// The layers of `initdb.sh` filled by the factory's plan: each reader
/// tries every table of the warehouse and reads exactly the gold schemas up
/// to its class, never bronze or silver (B4, #376).
#[laravel::test]
async fn each_class_reads_gold_only_through_its_own_reader_req_pipe_06_1_e7eb(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let script = plan_script(&deployed(&app, &second).await);
    let mut lake = Lake::open().await;
    lake.run(&script).await;
    let tables = lake.tables().await;
    assert_eq!(
        tables,
        [
            "bronze.open_rows",
            "bronze.tickets",
            "gold_v1.open_rows",
            "gold_v2.opac_tickets_per_day",
            "silver.tickets"
        ]
    );
    for (reader, class) in [("bi_read_v1", 1), ("bi_read_v2", 2)] {
        for table in &tables {
            let up_to_class = table
                .strip_prefix("gold_v")
                .and_then(|rest| rest.split('.').next())
                .is_some_and(|level| level.parse::<u8>().unwrap() <= class);
            assert_eq!(lake.reads(reader, table).await, up_to_class, "{reader} reading {table}");
        }
    }
    lake.close().await;
}

/// A table no deployed node writes leaves every layer on the next run:
/// one made by hand, and the tables of a pipeline whose source rose to V4,
/// which the platform's list leaves out (B10, #376).
#[laravel::test]
async fn a_table_no_deployed_pipeline_writes_leaves_every_layer_on_the_next_run(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let mut lake = Lake::open().await;
    lake.run(
        "CREATE TABLE bronze.stale (doc json); CREATE TABLE gold_v1.stale AS SELECT 1 AS n; \
         CREATE VIEW gold_v1.stale_view AS SELECT * FROM gold_v1.stale; \
         CREATE MATERIALIZED VIEW silver.stale_mat AS SELECT 1 AS n; \
         CREATE TABLE silver.stale_parts (n int) PARTITION BY RANGE (n); \
         CREATE TABLE silver.stale_part PARTITION OF silver.stale_parts FOR VALUES FROM (0) TO (9); \
         CREATE SCHEMA gold_v10; CREATE TABLE gold_v10.stale (n int); \
         CREATE SCHEMA gold_vx; CREATE TABLE gold_vx.kept (n int)",
    )
    .await;
    lake.admin("CREATE TABLE public.gold_v1_old (n int)").await;
    lake.run(&plan_script(&deployed(&app, &second).await)).await;
    let kept = lake.tables().await;
    assert!(!kept.iter().any(|table| table.contains(".stale")), "{kept:?}");
    assert_eq!(kept.len(), 5, "{kept:?}");
    assert_eq!(
        lake.objects("n.nspname IN ('gold_vx', 'public')").await,
        ["gold_vx.kept", "public.gold_v1_old"],
        "schemas other than the layers stay"
    );

    service("component:default/open", "V4", &org.teams[0]).await;
    let list = deployed(&app, &second).await;
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    lake.run(&plan_script(&list)).await;
    assert_eq!(
        lake.tables().await,
        ["bronze.tickets", "gold_v2.opac_tickets_per_day", "silver.tickets"]
    );
    lake.run(&plan_script(&json!([]))).await;
    assert_eq!(
        lake.tables().await,
        Vec::<String>::new(),
        "nothing deployed, nothing kept"
    );
    lake.close().await;
}

/// The first pipeline (the demo) fills one table per layer of the
/// warehouse: raw records in bronze, one row per ticket in silver, the
/// counts in the gold schema of its class.
#[laravel::test]
async fn the_demo_pipeline_fills_bronze_silver_and_gold_req_bi_03_1_a210(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let mut lake = Lake::open().await;
    lake.run(&plan_script(&deployed(&app, &second).await)).await;
    let mut counts = Vec::new();
    for table in ["bronze.tickets", "silver.tickets", "gold_v2.opac_tickets_per_day"] {
        let count: i64 = db::sqlx::query_scalar(db::sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(lake.session.as_mut().unwrap())
            .await
            .unwrap();
        counts.push(count);
    }
    let records = std::fs::read_to_string("bi/pipelines/fixtures/opac_tickets/bronze_tickets.json").unwrap();
    let records = serde_json::from_str::<Vec<Value>>(&records).unwrap().len();
    assert_eq!(counts, [records as i64, records as i64, 3]);
    lake.close().await;
}

/// Airflow's one DAG factory (`bi/dags/ulb_factory.py`, Airflow's classes
/// stood in) turns the platform's list into one DAG per deployed pipeline,
/// one task per node, plus the sweep; no DAG of its own.
#[laravel::test]
async fn every_deployed_pipeline_runs_through_the_one_dag_factory_req_pipe_05_1_09f0(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let path = std::env::temp_dir().join(format!("ulb-factory-{}.json", std::process::id()));
    std::fs::write(&path, deployed(&app, &second).await.to_string()).unwrap();
    let code = r#"
import json, sys
sys.path.insert(0, "bi/dags")
import test_ulb_dags
factory = test_ulb_dags.factory()

class Dag(test_ulb_dags.Stand):
    def __enter__(self):
        Dag.current, self.tasks = self, []
        return self

class Operator(test_ulb_dags.Stand):
    def __init__(self, **kwargs):
        super().__init__(**kwargs)
        Dag.current.tasks.append(self.task_id)

sys.modules["airflow.sdk"].DAG = Dag
sys.modules["airflow.providers.standard.operators.python"].PythonOperator = Operator
listed = json.load(open(sys.argv[1]))
factory.listed = lambda: listed
factory.build()
made = [d for d in test_ulb_dags.Stand.made if isinstance(d, Dag)]
print(json.dumps({d.dag_id: sorted(d.tasks) for d in made}))
"#;
    let out = std::process::Command::new("python3")
        .args(["-I", "-B", "-c", code, path.to_str().unwrap()])
        .output()
        .expect("python3 runs");
    std::fs::remove_file(&path).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let dags: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        dags,
        json!({
            "ulb_opac_tickets": ["bronze_tickets", "gold_opac_tickets_per_day", "silver_tickets"],
            "ulb_open_rows": ["bronze_open_rows", "gold_open_rows"],
            "ulb_sweep": ["sweep"],
        })
    );
}

/// Whether the list is complete: only then may Airflow drop the tables no
/// listed pipeline writes. An account without a key, or one that does not
/// see every deployed pipeline, gets `complete: false`, so a lost role
/// never wipes the warehouse (#376 review).
#[laravel::test]
async fn only_an_account_seeing_every_deployed_pipeline_gets_a_complete_list(app: Application) {
    let org = org().await;
    let complete = async |user: &User| {
        let (status, body) = read(&app, user, "bi_platform.pipelines.deployed", &json!({})).await;
        assert_eq!(status, 200, "{body}");
        (body["pipelines"].as_array().unwrap().len(), body["complete"].clone())
    };
    let nobody = person(&org, &[]).await;
    let v1 = person(&org, &[VIEW]).await;
    let v2 = person(&org, &[VIEW, READ_V2]).await;
    assert_eq!(complete(&nobody).await, (0, json!(false)), "no key");
    assert_eq!(complete(&v1).await, (0, json!(true)), "nothing deployed");
    let second = two_classes(&app, &org).await;
    assert_eq!(complete(&second).await, (2, json!(true)));
    assert_eq!(complete(&v2).await, (2, json!(true)));
    assert_eq!(complete(&v1).await, (1, json!(false)), "the V2 pipeline is hidden");
    assert_eq!(complete(&nobody).await, (0, json!(false)));
    // A pipeline left out because its source rose to V4 is no hidden one:
    // the list stays complete, so the sweep drops its tables (B10).
    service("component:default/open", "V4", &org.teams[0]).await;
    assert_eq!(complete(&second).await, (1, json!(true)));
    assert_eq!(
        complete(&v1).await,
        (0, json!(false)),
        "the V2 pipeline is still hidden"
    );
}

// --- #866: four eyes on the content, the version named, stored specs checked again

/// Deploys version `number` of `key` as `user` on the REST door.
async fn deploy_version(app: &Application, user: &User, key: &str, number: i64) -> u16 {
    let input = json!({ "key": key, "version": number });
    doors::rest(app, user, command("bi_platform.pipelines.deploy"), &input)
        .await
        .0
}

async fn deployment_count() -> i64 {
    db::query!("SELECT count(*) FROM bi_pipeline_deployments")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or_default()
}

/// Who may deploy, step by step: nobody who wrote a version since the last
/// deployed one up to the version deployed.
#[laravel::test]
async fn four_eyes_cover_every_author_since_the_last_deployed_version(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let a = person(&org, &[AUTHOR, DEPLOY]).await;
    let b = person(&org, &[AUTHOR, DEPLOY]).await;
    let c = person(&org, &[AUTHOR, DEPLOY]).await;
    let text = file("guarded", "Erst", &["component:default/open"]);
    assert_eq!(import(&app, &a, &text).await.0, 201, "a saves version 1");
    assert_eq!(
        import(&app, &b, &text.replace("Erst", "Nur ein Titel")).await.0,
        201,
        "b saves version 2 with only a new title"
    );
    let steps: [(&str, &User, i64, u16); 9] = [
        ("a wrote version 1, still in the range of 2", &a, 2, 403),
        ("b wrote version 2", &b, 2, 403),
        ("a wrote version 1 itself", &a, 1, 403),
        ("c wrote nothing", &c, 2, 201),
        ("2 is deployed: a redeploys it", &a, 2, 201),
        ("1 was never deployed: its author still may not", &a, 1, 403),
        ("b did not write version 1", &b, 1, 201),
        ("1 is deployed now: a rolls back to it", &a, 1, 201),
        ("a missing version", &c, 9, 404),
    ];
    for (what, who, number, expected) in steps {
        assert_eq!(deploy_version(&app, who, "guarded", number).await, expected, "{what}");
    }
    let restore = json!({ "key": "guarded", "number": 1 });
    let (status, body) = doors::rest(&app, &a, command("bi_platform.pipelines.restore"), &restore).await;
    assert_eq!(status, 201, "a restores version 1 as version 3: {body}");
    assert_eq!(deploy_version(&app, &a, "guarded", 3).await, 403, "a wrote version 3");
    assert_eq!(deploy_version(&app, &b, "guarded", 3).await, 201, "b reviews it");
}

/// A deploy names the version the reviewer saw: a version saved after the
/// review is never deployed in its place.
#[laravel::test]
async fn deploy_names_the_version_the_reviewer_saw(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    service("component:default/secret", "V2", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let reviewer = person(&org, &[DEPLOY, VIEW]).await;
    let text = file("named", "Erst", &["component:default/open"]);
    assert_eq!(import(&app, &author, &text).await.0, 201);
    assert_eq!(
        import(&app, &author, &file("hidden", "Geheim", &["component:default/secret"]))
            .await
            .0,
        201
    );
    let command = command("bi_platform.pipelines.deploy");
    let mut answers = Vec::new();
    for key in ["named", "hidden", "missing"] {
        let input = json!({ "key": key });
        let rest = doors::rest(&app, &reviewer, command, &input).await;
        let mcp = doors::tool(&app, &reviewer, command, &input).await;
        assert_eq!(rest.0, mcp.0, "{key}: both doors alike: {} {}", rest.1, mcp.1);
        answers.push(rest);
    }
    assert_eq!(answers[0].0, 422, "no version named: {}", answers[0].1);
    assert_eq!(answers[1], answers[2], "hidden answers exactly like missing");
    assert_eq!(
        app::bundles::bi_platform::deploy::deploy(reviewer.id, "named", None)
            .await
            .map_err(|error| error.status().as_u16())
            .map(|_| ()),
        Err(422),
        "the function itself"
    );
    assert_eq!(deployment_count().await, 0, "nothing deployed");
    assert_eq!(import(&app, &author, &text.replace("Erst", "Danach")).await.0, 201);
    assert_eq!(deploy_version(&app, &reviewer, "named", 1).await, 201);
    let listed = deployed(&app, &reviewer).await;
    assert_eq!(listed[0]["version"], 1, "the reviewed version runs: {listed}");
}

/// Writes version `number` of `key` straight into the database, as a
/// version saved before today's rules: `spec` (JSON) and its file `text`.
async fn plant(key: &str, number: i64, text: &str, spec: &str) {
    let statement = format!(
        "INSERT INTO bi_pipeline_versions (pipeline_id, number, text, spec, sources, created_by, saved_at)
         SELECT pipeline_id, {number}, $f${text}$f$, CAST($s${spec}$s$ AS jsonb), sources, created_by, saved_at
         FROM bi_pipeline_versions WHERE number = 1
           AND pipeline_id = (SELECT id FROM bi_pipelines WHERE key = '{key}')"
    );
    db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await)
        .await
        .unwrap();
}

/// Records a deployment of version `number` of `key` by `user` straight in
/// the database, as one made before today's rules.
async fn plant_deployment(key: &str, number: i64, user: &User) {
    let id = user.id;
    db::query!(
        "INSERT INTO bi_pipeline_deployments (pipeline_id, version_id, deployed_by, deployed_at)
         SELECT v.pipeline_id, v.id, {id}, now() FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
         WHERE p.key = {key} AND v.number = {number}"
    )
    .statement()
    .await
    .unwrap();
}

/// What a stored version may hold that today's rules refuse: the SQL of the
/// gold node replaced, or a spec of another shape.
const STORED: [(&str, Option<&str>); 5] = [
    ("a file read", Some("SELECT pg_read_file('/etc/passwd')")),
    ("a write", Some("DELETE count(*)")),
    (
        "a stacked statement",
        Some("SELECT 1; DROP TABLE gold_v1.x; SELECT count(*)"),
    ),
    (
        "a schema named in the SQL",
        Some("SELECT count(*) FROM pg_catalog.pg_authid, count(*)"),
    ),
    ("no spec at all", None),
];

#[laravel::test]
async fn every_consumer_of_a_stored_spec_runs_todays_validator(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[DEPLOY, VIEW]).await;
    let open = ["component:default/open"];
    for (index, (what, sql)) in STORED.into_iter().enumerate() {
        let key = format!("stored_{index}");
        let text = file(&key, "Alt", &open);
        assert_eq!(import(&app, &author, &text).await.0, 201, "{what}");
        let spec: String = db::query!(
            "SELECT v.spec::text FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
             WHERE p.key = {key} AND v.number = 1"
        )
        .scalar()
        .await
        .unwrap()
        .unwrap();
        let (bad_text, bad_spec) = match sql {
            Some(sql) => (
                text.replace("SELECT count(*)", sql),
                spec.replace("SELECT count(*)", sql),
            ),
            None => (text.clone(), r#"{"nodes": 5}"#.to_owned()),
        };
        let parsed = serde_json::from_str::<ulb_bundle_bi_platform::pipeline::Spec>(&bad_spec);
        assert!(
            parsed.is_err() || ulb_bundle_bi_platform::pipeline::validate(&parsed.unwrap()).is_err(),
            "{what}: today's validator refuses it, the row is a real case"
        );
        plant(&key, 2, &bad_text, &bad_spec).await;
        let before = deployment_count().await;
        assert_eq!(deploy_version(&app, &second, &key, 2).await, 422, "{what}: deploy");
        assert_eq!(deployment_count().await, before, "{what}: nothing deployed");
        if sql.is_some() {
            let restore = json!({ "key": key, "number": 2 });
            let (status, body) = doors::rest(&app, &author, command("bi_platform.pipelines.restore"), &restore).await;
            assert_eq!(status, 422, "{what}: restore {body}");
        }
        plant_deployment(&key, 2, &second).await;
    }
    assert_eq!(import(&app, &author, &file("fresh", "Neu", &open)).await.0, 201);
    assert_eq!(
        deploy_version(&app, &second, "fresh", 1).await,
        201,
        "the others still deploy"
    );
    let (status, body) = read(&app, &second, "bi_platform.pipelines.deployed", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    let keys: Vec<&str> = body["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["fresh"], "no planted version is listed to run: {body}");
    assert_eq!(body["complete"], false, "their tables stay until they are replaced");
    let copycat = file("copycat", "Kopie", &open).replace("_copycat", "_stored_0");
    assert_eq!(import(&app, &author, &copycat).await.0, 201);
    assert_eq!(
        deploy_version(&app, &second, "copycat", 1).await,
        422,
        "the tables of a refused version stay taken (P8)"
    );
}

/// Every read of a stored pipeline spec in the bundle is the checked door
/// or a use named here, with why it needs no check (#866).
const SPEC_READERS: [(&str, &str, &str); 5] = [
    ("pipelines.rs", "stored_spec", "the door: deserialises and validates"),
    (
        "pipelines.rs",
        "spec_of",
        "a diff for review; an old version must stay readable",
    ),
    ("pipelines.rs", "view", "the schedule shown in a list"),
    (
        "pipelines.rs",
        "export",
        "the stored file shown or downloaded, never run",
    ),
    (
        "deploy.rs",
        "node_names",
        "only the names a refused version keeps taken",
    ),
];

/// Whether `line` reads the stored spec of a version: the JSON field, a
/// destructured `Json`, or the column in SQL.
fn reads_stored_spec(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//")
        && (code.contains("spec.0")
            || code.contains("spec.clone().0")
            || code.contains("Json(spec")
            || code.contains("from_value::<Spec>")
            || ["spec FROM", "v.spec", "SELECT spec", "spec::text", "spec::jsonb"]
                .iter()
                .any(|sql| code.contains(sql)))
}

/// The name of the function `line` starts, if it starts one.
fn function_of(line: &str) -> Option<String> {
    let code = line.trim_start();
    let code = code
        .strip_prefix("pub(super) ")
        .or_else(|| code.strip_prefix("pub(crate) "))
        .unwrap_or(code);
    let code = code.strip_prefix("pub ").unwrap_or(code);
    let code = code.strip_prefix("const ").unwrap_or(code);
    let code = code.strip_prefix("async ").unwrap_or(code);
    let name = code.strip_prefix("fn ")?;
    Some(name.split(['(', '<']).next().unwrap_or_default().to_owned())
}

fn rust_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn stored_specs_are_read_through_one_door() {
    let mut files = Vec::new();
    rust_files(std::path::Path::new("src/bundles/bi_platform"), &mut files);
    let mut found = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "dashboards.rs" {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let mut function = String::new();
        for line in source.lines() {
            if let Some(started) = function_of(line) {
                function = started;
            }
            if reads_stored_spec(line) {
                found.push((name.clone(), function.clone()));
            }
        }
    }
    for (file, function) in &found {
        assert!(
            SPEC_READERS.iter().any(|(f, name, _)| f == file && name == function),
            "{file}: {function} reads a stored spec: use stored_spec or name it in SPEC_READERS"
        );
    }
    for (file, function, _) in SPEC_READERS {
        assert!(
            found.iter().any(|(f, name)| f == file && name == function),
            "{file}: {function} is listed but reads no stored spec any more"
        );
    }
    assert!(reads_stored_spec("let Json(spec) = version.spec;"));
    assert!(!reads_stored_spec("/// fn view reads spec.0"));
    assert_eq!(
        function_of("    pub(super) async fn stored_spec(v: &V)"),
        Some("stored_spec".to_owned())
    );
    assert_eq!(function_of("/// a doc with fn inside"), None);
}

/// SQL that opens an Airflow template, which PR 990's rule refuses: a
/// version stored before that rule is neither deployed nor run (#866).
const STORED_TEMPLATES: [(&str, &str); 3] = [
    ("an Airflow template", "SELECT '{{ var.value.secret }}' AS s, count(*)"),
    (
        "an Airflow statement",
        "SELECT '{% if true %}x{% endif %}' AS s, count(*)",
    ),
    ("an Airflow comment", "SELECT '{# x #}' AS s, count(*)"),
];

#[laravel::test]
async fn a_stored_template_is_never_deployed_or_run(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.teams[0]).await;
    let author = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[DEPLOY, VIEW]).await;
    for (index, (what, sql)) in STORED_TEMPLATES.into_iter().enumerate() {
        let key = format!("template_{index}");
        let text = file(&key, "Alt", &["component:default/open"]);
        assert_eq!(import(&app, &author, &text).await.0, 201, "{what}");
        assert_eq!(deploy_version(&app, &second, &key, 1).await, 201, "{what}: version 1");
        let spec: String = db::query!(
            "SELECT v.spec::text FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
             WHERE p.key = {key} AND v.number = 1"
        )
        .scalar()
        .await
        .unwrap()
        .unwrap();
        let bad_spec = spec.replace("SELECT count(*)", sql);
        let parsed: ulb_bundle_bi_platform::pipeline::Spec = serde_json::from_str(&bad_spec).unwrap();
        assert!(
            ulb_bundle_bi_platform::pipeline::validate(&parsed).is_err(),
            "{what}: today's validator refuses it"
        );
        plant(&key, 2, &text.replace("SELECT count(*)", sql), &bad_spec).await;
        assert_eq!(deploy_version(&app, &second, &key, 2).await, 422, "{what}: deploy");
        plant_deployment(&key, 2, &second).await;
    }
    let (status, body) = read(&app, &second, "bi_platform.pipelines.deployed", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["pipelines"], json!([]), "no template reaches Airflow: {body}");
    assert_eq!(body["complete"], false, "their tables stay until they are replaced");
}

/// A source that rises to a class the zone does not admit after its
/// pipeline was deployed leaves the graph with everything reading it: the
/// list stays complete for Airflow, and the next run removes its tables
/// from every layer (B5, #376).
#[laravel::test]
async fn a_source_risen_above_the_zone_leaves_every_layer_on_the_next_run(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let mut lake = Lake::open().await;
    lake.run(&plan_script(&deployed(&app, &second).await)).await;
    assert!(lake.tables().await.iter().any(|table| table.contains("tickets")));
    let zone = app::zones::ZONE;
    for class in [ulb_core::InformationClass::V3, ulb_core::InformationClass::V4] {
        if zone.admits(class) {
            continue;
        }
        service("component:default/opac", class.label(), &org.teams[0]).await;
        let (status, body) = read(&app, &second, "bi_platform.pipelines.deployed", &json!({})).await;
        assert_eq!(status, 200, "{body}");
        let keys: Vec<&str> = body["pipelines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pipeline| pipeline["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            keys,
            ["open_rows"],
            "{}: only the pipeline the zone admits",
            class.label()
        );
        assert_eq!(body["complete"], true, "{}: the sweep may run", class.label());
        lake.run(&plan_script(&body["pipelines"])).await;
        let kept = lake.tables().await;
        assert!(
            !kept.iter().any(|table| table.contains("tickets")),
            "{}: no layer keeps the risen source: {kept:?}",
            class.label()
        );
        service("component:default/opac", "V2", &org.teams[0]).await;
        lake.run(&plan_script(&deployed(&app, &second).await)).await;
    }
    lake.close().await;
}

/// Every pipeline file of `bi/pipelines/`, as `(key, text)`.
fn pipeline_files() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir("bi/pipelines")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "py"))
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            let spec = ulb_bundle_bi_platform::pipeline::parse(&text).unwrap();
            (spec.key, text)
        })
        .collect();
    files.sort();
    files
}

/// Every pipeline file runs on both databases (#376, AC7): on plain
/// PostgreSQL here, from its own fixtures, filling every gold table; and on
/// pg_ducklake in the smoke test, whose pinned list names every file.
#[laravel::test]
async fn every_pipeline_file_runs_on_both_databases(app: Application) {
    let (list, files) = every_file_deployed(&app).await;
    let pinned: Value = serde_json::from_str(&std::fs::read_to_string("tests/bi/deployed-demo.json").unwrap()).unwrap();
    let keys = |list: &Value| -> Vec<String> {
        let mut keys: Vec<String> = keys_of(list).into_iter().map(str::to_owned).collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&list), files, "every file is deployed");
    assert_eq!(keys(&pinned), files, "the smoke test on pg_ducklake runs every file");
    let mut lake = Lake::open().await;
    lake.run(&plan_with(&list, "bi/pipelines/fixtures")).await;
    for table in layer_tables(&list) {
        if !table.starts_with("gold_") {
            continue;
        }
        let count: i64 = db::sqlx::query_scalar(db::sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(lake.session.as_mut().unwrap())
            .await
            .unwrap();
        assert!(count > 0, "{table} is filled from its pipeline's fixtures");
    }
    lake.close().await;
}

/// Imports and deploys every pipeline file of `bi/pipelines/` (its sources
/// V2) and checks each has a fixture per source; the deployed list and the
/// files' keys, sorted.
async fn every_file_deployed(app: &Application) -> (Value, Vec<String>) {
    let org = org().await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let files = pipeline_files();
    assert!(!files.is_empty());
    for (key, text) in &files {
        let spec = ulb_bundle_bi_platform::pipeline::parse(text).unwrap();
        for reference in ulb_bundle_bi_platform::pipeline_sources(&spec) {
            service(&reference, "V2", &org.teams[0]).await;
        }
        for node in &spec.nodes {
            if matches!(node.kind, ulb_bundle_bi_platform::pipeline::Kind::Source { .. }) {
                let fixture = format!("bi/pipelines/fixtures/{key}/{}.json", node.name);
                assert!(std::path::Path::new(&fixture).is_file(), "{key}: no fixture {fixture}");
            }
        }
        assert_eq!(import(app, &author, text).await.0, 201, "{key}");
        assert_eq!(deploy(app, &second, key).await.0, 201, "{key}");
    }
    let list = deployed(app, &second).await;
    (list, files.into_iter().map(|(key, _)| key).collect())
}

/// The SQL of one run of the deployed `list` on plain PostgreSQL, loading
/// the sources from the fixtures root `fixtures`.
fn plan_with(list: &Value, fixtures: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-plan-{}-{}.json", std::process::id(), rand_suffix()));
    std::fs::write(&path, list.to_string()).unwrap();
    let out = std::process::Command::new("python3")
        .args(["-I", "-B", "bi/dags/ulb_plan.py", path.to_str().unwrap()])
        .args(["--plain", "--fixtures", fixtures])
        .output()
        .expect("python3 runs");
    std::fs::remove_file(&path).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Every table the deployed `list` writes, as `schema.table`.
fn layer_tables(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .flat_map(|pipeline| pipeline["targets"].as_array().unwrap())
        .map(|target| {
            format!(
                "{}.{}",
                target["schema"].as_str().unwrap(),
                target["table"].as_str().unwrap()
            )
        })
        .collect()
}

/// The rows of every table of `list`, each table's rows as sorted text.
async fn contents(lake: &mut Lake, list: &Value) -> Vec<(String, Vec<String>)> {
    let mut contents = Vec::new();
    for table in layer_tables(list) {
        let rows: Vec<String> = db::sqlx::query_scalar(db::sqlx::AssertSqlSafe(format!(
            "SELECT t::text FROM {table} t ORDER BY 1"
        )))
        .fetch_all(lake.session.as_mut().unwrap())
        .await
        .unwrap();
        contents.push((table, rows));
    }
    contents
}

/// A record the API no longer answers, because its artifact was flagged
/// V4 or deleted (the API hides both from technical accounts, which never
/// review: `tests/v4_flags_doors.rs`, `a_technical_account_never_reviews_even_with_the_key`),
/// is in no layer after one run (#376, AC6, B10): for every pipeline file,
/// a run without the first record of each source leaves every table
/// exactly as a warehouse built from the shorter answer alone. Plain
/// PostgreSQL here; DuckLake's snapshot expiry is `tests/bi/smoke.sh`'s.
#[laravel::test]
async fn a_flagged_or_deleted_artifact_is_in_no_layer_after_one_run(app: Application) {
    let (list, files) = every_file_deployed(&app).await;
    let shorter = std::env::temp_dir().join(format!("ulb-shorter-{}-{}", std::process::id(), rand_suffix()));
    for key in &files {
        std::fs::create_dir_all(shorter.join(key)).unwrap();
        for entry in std::fs::read_dir(format!("bi/pipelines/fixtures/{key}")).unwrap() {
            let path = entry.unwrap().path();
            let mut records: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert!(
                records.len() > 1,
                "{}: a fixture holds at least two records",
                path.display()
            );
            records.remove(0);
            std::fs::write(
                shorter.join(key).join(path.file_name().unwrap()),
                Value::from(records).to_string(),
            )
            .unwrap();
        }
    }
    let shorter_root = shorter.to_str().unwrap().to_owned();
    // One warehouse at a time: each holds the server's roles in its
    // transaction until it is closed.
    let mut fresh = Lake::open().await;
    fresh.run(&plan_with(&list, &shorter_root)).await;
    let expected = contents(&mut fresh, &list).await;
    fresh.close().await;
    let mut lake = Lake::open().await;
    lake.run(&plan_with(&list, "bi/pipelines/fixtures")).await;
    let before = contents(&mut lake, &list).await;
    lake.run(&plan_with(&list, &shorter_root)).await;
    let after = contents(&mut lake, &list).await;
    lake.close().await;
    std::fs::remove_dir_all(&shorter).unwrap();
    for ((table, rows_before), (_, rows_after)) in before.iter().zip(&after) {
        if table.starts_with("bronze.") {
            assert_ne!(rows_before, rows_after, "{table}: the first record reached it before");
        }
    }
    assert_eq!(
        after, expected,
        "nothing of a record the API no longer answers stays in a layer"
    );
}

/// The keys of a deployed list, in order.
fn keys_of(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap())
        .collect()
}

/// A technical account (Airflow's) gets a deployed pipeline only up to the
/// clearance of the warehouse connection (#369, B6); the list stays
/// complete, so the sweep drops the tables of a pipeline above it. A
/// person's list is limited by their own clearance only.
#[laravel::test]
async fn the_warehouse_loads_only_up_to_its_connections_clearance(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let airflow = person(&org, &[VIEW, READ_V2]).await;
    db::query!("UPDATE users SET kind = 'technical' WHERE id = {airflow.id}")
        .statement()
        .await
        .unwrap();
    let every = deployed(&app, &second).await;
    assert_eq!(keys_of(&every).len(), 2, "a person sees both classes");
    let token = app::registry::reader::issue(&airflow.email, "Airflow")
        .await
        .unwrap()
        .unwrap();
    let state = || {
        let app = &app;
        let token = &token;
        async move {
            // As Airflow reads it: with the technical account's token.
            let response = app
                .get("/api/bi/deployed-pipelines")
                .header("authorization", format!("Bearer {token}"))
                .await;
            assert_eq!(response.status().as_u16(), 200, "{}", response.text());
            response.json()
        }
    };
    let start = state().await;
    assert_eq!(
        keys_of(&start["pipelines"]),
        ["open_rows"],
        "a new warehouse connection is cleared for V1"
    );
    assert_eq!(start["complete"], true, "the V2 pipeline's tables are swept");
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('bi-warehouse', 'V2', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    let cleared = state().await;
    let mut keys = keys_of(&cleared["pipelines"]);
    keys.sort_unstable();
    assert_eq!(keys, ["opac_tickets", "open_rows"]);
    assert_eq!(cleared["complete"], true);
    let kinds = app::outbox::connections::every_kind().await.unwrap();
    assert!(kinds.iter().any(|kind| kind == "bi-warehouse"), "admins can clear it");
}

/// A technical account with a reader token, holding `keys`.
async fn technical(org: &Org, keys: &[&str]) -> String {
    let user = person(org, keys).await;
    db::query!("UPDATE users SET kind = 'technical' WHERE id = {user.id}")
        .statement()
        .await
        .unwrap();
    app::registry::reader::issue(&user.email, "Airflow")
        .await
        .unwrap()
        .unwrap()
}

/// The deployed list as Airflow reads it, with the reader `token`.
async fn airflow_reads(app: &Application, token: &str) -> Value {
    let response = app
        .get("/api/bi/deployed-pipelines")
        .header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(response.status().as_u16(), 200, "{}", response.text());
    response.json()
}

/// The sorted keys of an answer and its `complete` flag.
fn keys_and_flag(answer: &Value) -> (Vec<String>, Value) {
    let mut keys: Vec<String> = keys_of(&answer["pipelines"]).into_iter().map(str::to_owned).collect();
    keys.sort();
    (keys, answer["complete"].clone())
}

/// The warehouse clearance holds for a pipeline by its highest node (one
/// V1 and one V2 source make it V2); a technical account that does not see
/// a pipeline below the clearance still gets an incomplete list; and once
/// the clearance is lowered, one run drops every table of the pipelines
/// above it (B6).
#[laravel::test]
async fn the_warehouse_clearance_holds_by_the_highest_node_and_the_sweep_follows_it(app: Application) {
    let org = org().await;
    let second = two_classes(&app, &org).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let mixed = "\"\"\"Both classes.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
        pipeline(key=\"mixed\", title=\"Gemischt\")\n\n\n\
        @source(api=\"/api/catalog/component/default/open\", services=[\"component:default/open\"])\ndef bronze_low(): ...\n\n\n\
        @source(api=\"/api/catalog/component/default/opac\", services=[\"component:default/opac\"])\ndef bronze_high(): ...\n\n\n\
        @sql(layer=\"gold\")\ndef gold_mixed(bronze_low, bronze_high):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
        SELECT count(*) AS n FROM {bronze_low} CROSS JOIN {bronze_high}\n        \"\"\"\n";
    assert_eq!(import(&app, &author, mixed).await.0, 201);
    assert_eq!(deploy(&app, &second, "mixed").await.0, 201);
    let cleared = technical(&org, &[VIEW, READ_V2]).await;
    let blind = technical(&org, &[VIEW]).await;
    let all =
        |keys: &[&str]| -> (Vec<String>, Value) { (keys.iter().map(|key| (*key).to_owned()).collect(), json!(true)) };
    assert_eq!(
        keys_and_flag(&airflow_reads(&app, &cleared).await),
        all(&["open_rows"]),
        "V1: the mixed pipeline is V2"
    );
    assert_eq!(keys_and_flag(&airflow_reads(&app, &blind).await), all(&["open_rows"]));
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('bi-warehouse', 'V2', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    let full = airflow_reads(&app, &cleared).await;
    assert_eq!(keys_and_flag(&full), all(&["mixed", "opac_tickets", "open_rows"]));
    assert_eq!(
        keys_and_flag(&airflow_reads(&app, &blind).await),
        (vec!["open_rows".to_owned()], json!(false)),
        "a technical account that does not see a pipeline below the clearance blocks the sweep"
    );
    db::query!("UPDATE data_connections SET cleared_up_to = 'V1' WHERE kind = 'bi-warehouse'")
        .statement()
        .await
        .unwrap();
    let lowered = airflow_reads(&app, &cleared).await;
    assert_eq!(keys_and_flag(&lowered), all(&["open_rows"]));
    let mut lake = Lake::open().await;
    lake.run(&plan_with(&full["pipelines"], "bi/pipelines/fixtures")).await;
    let high = |tables: &[String]| -> Vec<String> {
        tables
            .iter()
            .filter(|table| {
                [
                    "bronze.tickets",
                    "silver.tickets",
                    "gold_v2.opac_tickets_per_day",
                    "bronze.low",
                    "bronze.high",
                    "gold_v2.mixed",
                ]
                .contains(&table.as_str())
            })
            .cloned()
            .collect()
    };
    assert_eq!(high(&lake.tables().await).len(), 6, "{:?}", lake.tables().await);
    lake.run(&plan_with(&lowered["pipelines"], "bi/pipelines/fixtures"))
        .await;
    let left = lake.tables().await;
    lake.close().await;
    assert_eq!(
        high(&left),
        Vec::<String>::new(),
        "one run drops every table above the clearance"
    );
    assert!(left.iter().any(|table| table.starts_with("gold_v1.")), "{left:?}");
}
