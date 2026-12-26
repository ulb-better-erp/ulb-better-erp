//! #1047: four eyes on the content, not on who saved it. Restoring an old
//! version, or importing its file again under a new title, saves the old
//! author's content under another name; that content was never deployed,
//! so its author still may not deploy it.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;
const DEPLOY: &str = app::bundles::bi_platform::deploy::DEPLOY;

const OPEN: &str = "component:default/open";
const OTHER: &str = "component:default/other";

struct Org {
    root: OrgUnit,
    team: OrgUnit,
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
    let team = unit(Some(&root), "team-a").await;
    Org { root, team }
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

async fn import(app: &Application, user: &User, text: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("bi_platform.pipelines.import"),
        &json!({ "file": text }),
    )
    .await
}

/// The number of the latest version of `key`, read from the database.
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

/// Deploys version `number` of `key` as `user` on the REST door.
async fn deploy_version(app: &Application, user: &User, key: &str, number: i64) -> u16 {
    let input = json!({ "key": key, "version": number });
    doors::rest(app, user, command("bi_platform.pipelines.deploy"), &input)
        .await
        .0
}

/// Three authors who may deploy, and the services the files read.
async fn three(org: &Org) -> [User; 3] {
    service(OPEN, "V1", &org.team).await;
    service(OTHER, "V1", &org.team).await;
    [
        person(org, &[AUTHOR, DEPLOY]).await,
        person(org, &[AUTHOR, DEPLOY]).await,
        person(org, &[AUTHOR, DEPLOY]).await,
    ]
}

/// A imports version 1 (content X), B version 2 (content Y), C deploys 2.
async fn x_then_y_deployed(app: &Application, [a, b, c]: &[User; 3]) -> String {
    let x = file("guarded", "Erst", &[OPEN]);
    let y = file("guarded", "Zweit", &[OTHER]);
    assert_eq!(import(app, a, &x).await.0, 201, "a saves version 1 (X)");
    assert_eq!(import(app, b, &y).await.0, 201, "b saves version 2 (Y)");
    assert_eq!(deploy_version(app, c, "guarded", 2).await, 201, "c deploys Y");
    x
}

/// B restores version 1 as version 3: X is A's content and was never
/// deployed, so A still may not deploy it; C, who wrote none of it, may.
#[laravel::test]
async fn a_restored_version_keeps_its_original_author_from_deploying_it(app: Application) {
    let org = org().await;
    let people = three(&org).await;
    let [a, b, c] = &people;
    x_then_y_deployed(&app, &people).await;
    let restore = json!({ "key": "guarded", "number": 1 });
    let (status, body) = doors::rest(&app, b, command("bi_platform.pipelines.restore"), &restore).await;
    assert_eq!(status, 201, "b restores version 1 as version 3: {body}");
    assert_eq!(latest_number("guarded").await, Some(3));
    assert_eq!(
        deploy_version(&app, a, "guarded", 3).await,
        403,
        "a wrote X, nobody reviewed it"
    );
    assert_eq!(deploy_version(&app, b, "guarded", 3).await, 403, "b saved version 3");
    assert_eq!(deploy_version(&app, c, "guarded", 3).await, 201, "c reviews it");
}

/// B imports A's file again with only a new title instead of restoring:
/// the content is still A's, never deployed, so A still may not deploy it.
#[laravel::test]
async fn a_reimported_file_under_a_new_title_keeps_its_author_from_deploying_it(app: Application) {
    let org = org().await;
    let people = three(&org).await;
    let [a, b, c] = &people;
    let x = x_then_y_deployed(&app, &people).await;
    let again = x.replace("Erst", "Ein neuer Titel");
    assert_ne!(again, x);
    assert_eq!(import(&app, b, &again).await.0, 201, "b saves X as version 3");
    assert_eq!(latest_number("guarded").await, Some(3));
    assert_eq!(
        deploy_version(&app, a, "guarded", 3).await,
        403,
        "a wrote X, nobody reviewed it"
    );
    assert_eq!(deploy_version(&app, c, "guarded", 3).await, 201, "c reviews it");
}
