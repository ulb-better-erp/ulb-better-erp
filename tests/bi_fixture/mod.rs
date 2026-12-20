//! Fixtures of the BI tests: an organisation with two teams, persons with
//! keys, catalog services with a data class, datasets, the demo gold
//! table, and a call through both doors.
#![allow(dead_code)]

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

use crate::doors;

pub struct Org {
    pub root: OrgUnit,
    pub teams: [OrgUnit; 2],
}

pub async fn unit(parent: Option<&OrgUnit>, name: &str) -> OrgUnit {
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

pub async fn org() -> Org {
    let root = unit(None, "wurzel").await;
    let first = unit(Some(&root), "team-a").await;
    let second = unit(Some(&root), "team-b").await;
    Org {
        root,
        teams: [first, second],
    }
}

/// A member of `member_of` holding `keys` on `on`.
pub async fn person(member_of: &OrgUnit, keys: &[&str], on: &OrgUnit, root: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: member_of.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if !keys.is_empty() {
        let role = create!(Role {
            org_unit_id: root.id,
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
            org_unit_id: on.id
        })
        .await
        .unwrap();
    }
    user
}

/// Stores the data class and owning team of service `reference`.
pub async fn service(reference: &str, class: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(class));
    values.insert("confidentiality_code".to_owned(), json!("V1"));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .unwrap();
}

pub async fn dataset(key: &str, sources: &[&str]) {
    let admin = User::factory().create().await.unwrap();
    let dataset = ulb_bundle_bi_platform::check(&ulb_bundle_bi_platform::DatasetInput {
        key: key.to_owned(),
        title: key.to_owned(),
        description: String::new(),
        sources: sources.iter().map(|source| (*source).to_owned()).collect(),
    })
    .unwrap();
    app::bundles::bi_platform::register(admin.id, &dataset).await.unwrap();
}

pub fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// `name` through both doors; they must answer alike.
pub async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "{name}: REST and MCP alike");
    }
    rest
}

/// The demo gold table of the model `opac_tickets_per_day`, as the pipeline
/// of #376 builds it: 40 days back from today, `ticket_count` = days back
/// + 1, `mail` for the last five days, `portal` before.
pub async fn gold_table() {
    let connection = laravel::db::default_connection().unwrap();
    for sql in [
        "CREATE SCHEMA IF NOT EXISTS gold_v2",
        "CREATE TABLE IF NOT EXISTS gold_v2.opac_tickets_per_day \
            (day date NOT NULL, state text NOT NULL, channel text NOT NULL, ticket_count bigint NOT NULL)",
        "TRUNCATE gold_v2.opac_tickets_per_day",
        "INSERT INTO gold_v2.opac_tickets_per_day \
            SELECT CAST(now() AT TIME ZONE 'UTC' AS date) - d, \
                CASE WHEN d % 2 = 0 THEN 'open' ELSE 'solved' END, \
                CASE WHEN d < 5 THEN 'mail' ELSE 'portal' END, d + 1 \
            FROM generate_series(0, 39) d",
    ] {
        connection.query(sql).unprepared().await.unwrap();
    }
}
