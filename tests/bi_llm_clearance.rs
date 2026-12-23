//! A clearance holds for what two persons saw (#912): the connection of an
//! LLM provider is cleared for the provider's address and key file. Once
//! either is changed, the connection is back at its start clearance and a
//! waiting request is void; a key file serves one provider. The rule is
//! built into the clearance itself: every source of configured connection
//! kinds (`KindSource`) names what a kind stands for, and a row decided
//! for something else counts as no row.

mod doors;

use std::sync::atomic::{AtomicU64, Ordering};

use app::bundles::bi_platform::llm::MANAGE_LLM;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::connections;
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::InformationClass;
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

static FILES: AtomicU64 = AtomicU64::new(0);

/// A key file of its own per call, in the key directory of the tests.
fn key_file() -> String {
    let path = std::env::temp_dir().join(format!(
        "llm-clearance-{}-{}",
        std::process::id(),
        FILES.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(&path, "sk-clearance-test\n").unwrap();
    path.to_string_lossy().into_owned()
}

/// Two persons who manage providers and clear connections on the root.
async fn people() -> (User, User) {
    let kind = create!(OrgUnitKind {
        key: "ebene",
        label: "Ebene",
        isolated: false,
        owns_services: false
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: None,
        kind_id: kind.id,
        name: "Wurzel"
    })
    .await
    .unwrap();
    let role = create!(Role {
        org_unit_id: root.id,
        name: "KI-Admin"
    })
    .await
    .unwrap();
    for key in [MANAGE_LLM, CONNECTIONS_CLEAR] {
        create!(RolePermission {
            role_id: role.id,
            permission: key
        })
        .await
        .unwrap();
    }
    let first = User::factory().create().await.unwrap();
    let second = User::factory().create().await.unwrap();
    for user in [&first, &second] {
        create!(OrgUnitMember {
            org_unit_id: root.id,
            user_id: user.id
        })
        .await
        .unwrap();
        create!(RoleAssignment {
            role_id: role.id,
            user_id: user.id,
            org_unit_id: root.id
        })
        .await
        .unwrap();
    }
    (first, second)
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

fn provider(name: &str, base_url: &str, key_file: &str) -> Value {
    json!({
        "name": name,
        "base_url": base_url,
        "models": ["klein"],
        "default_model": "klein",
        "key_file": key_file,
        "daily_tokens_per_person": 100,
        "monthly_tokens": 100_000,
    })
}

/// Saves `input` and gives the class the answer shows the connection
/// cleared for.
async fn saved(app: &Application, admin: &User, input: &Value) -> Value {
    let (status, body) = doors::rest(app, admin, command("bi_platform.llm.providers.save"), input).await;
    assert_eq!(status, 200, "{body}");
    body["cleared_up_to"].clone()
}

/// One person's step of clearing `kind` for V2: the status of the answer.
async fn clear(app: &Application, person: &User, kind: &str) -> Value {
    let raise = json!({ "kind": kind, "class": "V2" });
    let (status, body) = doors::rest(app, person, command("data_access.connections.clear"), &raise).await;
    assert_eq!(status, 200, "{body}");
    body["status"].clone()
}

/// What the list of connections shows for `kind`: cleared, requested.
async fn listed(app: &Application, person: &User, kind: &str) -> (Value, Value) {
    let (_, body) = doors::rest(app, person, command("data_access.connections.index"), &json!({})).await;
    let row = body["connections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == kind)
        .cloned()
        .unwrap_or_else(|| panic!("{kind} is not listed: {body}"));
    (row["cleared_up_to"].clone(), row["requested_up_to"].clone())
}

const URL: &str = "https://llm-a.example.org/v1";
const ELSEWHERE: &str = "https://llm-b.example.org/v1";

#[laravel::test]
async fn a_clearance_falls_when_the_address_or_the_key_file_changes(app: Application) {
    let (first, second) = people().await;
    let key = key_file();
    let intern = provider("intern", URL, &key);
    assert_eq!(saved(&app, &first, &intern).await, json!("V1"));
    assert_eq!(clear(&app, &first, "llm-intern").await, json!("requested"));
    assert_eq!(clear(&app, &second, "llm-intern").await, json!("cleared"));
    assert_eq!(connections::cleared("llm-intern").await.unwrap(), InformationClass::V2);

    // Saved again as it is, or with other models and budgets: still cleared.
    assert_eq!(saved(&app, &first, &intern).await, json!("V2"));
    let mut budget = intern.clone();
    budget["models"] = json!(["klein", "gross"]);
    budget["monthly_tokens"] = json!(5);
    assert_eq!(saved(&app, &first, &budget).await, json!("V2"));

    // Another address, or another key file: back at the start, on every
    // way the clearance is read.
    for changed in [
        provider("intern", ELSEWHERE, &key),
        provider("intern", URL, &key_file()),
    ] {
        assert_eq!(saved(&app, &first, &changed).await, json!("V1"), "{changed}");
        assert_eq!(connections::cleared("llm-intern").await.unwrap(), InformationClass::V1);
        assert_eq!(
            listed(&app, &second, "llm-intern").await,
            (json!("V1"), Value::Null),
            "{changed}"
        );
    }

    // What the two persons cleared is cleared again once it is back.
    assert_eq!(saved(&app, &first, &intern).await, json!("V2"));

    // A new clearance for the changed provider needs both persons again
    // and replaces the old one.
    let moved = provider("intern", ELSEWHERE, &key);
    assert_eq!(saved(&app, &first, &moved).await, json!("V1"));
    assert_eq!(clear(&app, &second, "llm-intern").await, json!("requested"));
    assert_eq!(connections::cleared("llm-intern").await.unwrap(), InformationClass::V1);
    assert_eq!(clear(&app, &first, "llm-intern").await, json!("cleared"));
    assert_eq!(saved(&app, &first, &moved).await, json!("V2"));
    assert_eq!(saved(&app, &first, &intern).await, json!("V1"));
}

#[laravel::test]
async fn a_request_for_a_raise_is_void_once_the_provider_changed(app: Application) {
    let (first, second) = people().await;
    let key = key_file();
    saved(&app, &first, &provider("intern", URL, &key)).await;
    assert_eq!(clear(&app, &first, "llm-intern").await, json!("requested"));
    assert_eq!(listed(&app, &second, "llm-intern").await, (json!("V1"), json!("V2")));
    // The first person asked for the old address. The second person's
    // step for the new one only asks again; nothing is cleared.
    saved(&app, &first, &provider("intern", ELSEWHERE, &key)).await;
    assert_eq!(listed(&app, &second, "llm-intern").await, (json!("V1"), Value::Null));
    assert_eq!(clear(&app, &second, "llm-intern").await, json!("requested"));
    assert_eq!(connections::cleared("llm-intern").await.unwrap(), InformationClass::V1);
    assert_eq!(clear(&app, &first, "llm-intern").await, json!("cleared"));
    assert_eq!(connections::cleared("llm-intern").await.unwrap(), InformationClass::V2);
}

#[laravel::test]
async fn a_key_file_serves_one_provider(app: Application) {
    let (first, _) = people().await;
    let key = key_file();
    saved(&app, &first, &provider("intern", URL, &key)).await;
    let save = command("bi_platform.llm.providers.save");
    let other = provider("anderer", ELSEWHERE, &key);
    for (status, body) in [
        doors::rest(&app, &first, save, &other).await,
        doors::tool(&app, &first, save, &other).await,
    ] {
        assert_eq!(status, 422, "{body}");
        assert!(body.to_string().contains("another provider"), "{body}");
    }
    let providers: Option<i64> = db::query!("SELECT count(*) FROM bi_llm_providers")
        .scalar()
        .await
        .unwrap();
    assert_eq!(providers, Some(1));
    // Its own provider keeps it, and a key file of its own is fine.
    saved(&app, &first, &provider("intern", ELSEWHERE, &key)).await;
    saved(&app, &first, &provider("anderer", ELSEWHERE, &key_file())).await;
}

/// The rule for every source of configured kinds, not only this one: a
/// kind that stands for something an account can change names it, and a
/// row decided for something else, or for nothing, is no clearance and no
/// request. A kind that stands for nothing of the sort keeps its row.
#[laravel::test]
async fn a_row_decided_for_another_target_counts_for_no_kind(app: Application) {
    let (first, second) = people().await;
    saved(&app, &first, &provider("intern", URL, &key_file())).await;
    let (_, body) = doors::rest(&app, &first, command("data_access.connections.index"), &json!({})).await;
    let kinds: Vec<String> = body["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["kind"].as_str().unwrap().to_owned())
        .collect();
    assert!(kinds.len() > 3, "{kinds:?}");
    let now = laravel::now().timestamp();
    let asked = first.id.cast_signed();
    let mut bound = Vec::new();
    for kind in &kinds {
        let target = connections::target(kind).await.unwrap();
        for stale in [Some("another target"), None] {
            if stale == target.as_deref() {
                continue;
            }
            db::query!("DELETE FROM data_connections WHERE kind = {kind}")
                .update()
                .await
                .unwrap();
            db::query!(
                "INSERT INTO data_connections (kind, cleared_up_to, requested_up_to, requested_by, target, created_at, updated_at)
                 VALUES ({kind}, 'V2', 'V3', {asked}, {stale}, {now}, {now})"
            )
            .update()
            .await
            .unwrap();
            let start = connections::start(kind);
            assert_eq!(connections::cleared(kind).await.unwrap(), start, "{kind}");
            assert_eq!(
                listed(&app, &second, kind).await,
                (json!(start.label()), Value::Null),
                "{kind}"
            );
        }
        if target.is_some() {
            bound.push(kind.clone());
        }
    }
    assert_eq!(bound, ["llm-intern"], "the kinds an account can point elsewhere");
}

/// The migration keeps the clearances given before the rule by writing
/// what each provider stands for now; it must write it as the platform
/// does, or every such clearance would be gone.
#[laravel::test]
async fn the_migration_writes_a_providers_target_as_the_platform_does(app: Application) {
    let (first, _) = people().await;
    saved(&app, &first, &provider("intern", URL, &key_file())).await;
    const WRITTEN: &str =
        "encode(sha256(convert_to(provider.base_url || chr(10) || provider.key_file, 'UTF8')), 'hex')";
    let migration = include_str!("../database/migrations/2026_12_23_120000_add_target_to_data_connections.rs");
    assert!(
        migration.contains(WRITTEN),
        "the migration writes the target another way"
    );
    let by_database: Option<String> = db::query!(
        "SELECT encode(sha256(convert_to(provider.base_url || chr(10) || provider.key_file, 'UTF8')), 'hex')
           FROM bi_llm_providers AS provider WHERE provider.name = 'intern'"
    )
    .scalar()
    .await
    .unwrap();
    assert!(by_database.is_some());
    assert_eq!(by_database, connections::target("llm-intern").await.unwrap());
    assert_eq!(connections::target("llm-keiner").await.unwrap(), None);
    assert_eq!(connections::target("gitlab").await.unwrap(), None);
}

/// A sender holds the provider it read before; the clearance asked for it
/// is the one of that address and key file, whatever the table says by
/// now. So a chat begun on a changed provider stays at V1 after the
/// provider is saved back, and nothing is sent.
#[laravel::test]
async fn a_sender_is_cleared_only_for_the_address_and_key_it_sends_to(app: Application) {
    use app::bundles::bi_platform::llm;
    use ulb_bundle_bi_platform::llm::{ChatRequest, Message, Role};
    let (first, second) = people().await;
    let key = key_file();
    saved(&app, &first, &provider("intern", URL, &key)).await;
    clear(&app, &first, "llm-intern").await;
    clear(&app, &second, "llm-intern").await;
    let stored = llm::provider(Some("intern")).await.unwrap();
    assert_eq!(llm::cleared(&stored).await.unwrap(), InformationClass::V2);
    let mut moved = stored.clone();
    moved.base_url = ELSEWHERE.to_owned();
    let mut rekeyed = stored.clone();
    rekeyed.key_file = key_file();
    let http = laravel::http::client::fake();
    let request = ChatRequest {
        model: "klein".to_owned(),
        messages: vec![Message::text(Role::User, "Fasse zusammen.")],
        tools: Vec::new(),
        max_tokens: 5,
    };
    for held in [&moved, &rekeyed] {
        assert_eq!(llm::cleared(held).await.unwrap(), InformationClass::V1);
        let refused = llm::complete(first.id, held, &request, "llm-test", InformationClass::V2)
            .await
            .unwrap_err();
        assert_eq!(refused.status().as_u16(), 403, "{refused}");
    }
    http.assert_nothing_sent();
}

/// Providers that shared a key file before the rule keep no clearance
/// through the migration: its statement leaves their rows without target.
#[laravel::test]
async fn the_migration_stamps_no_provider_that_shares_its_key_file(app: Application) {
    let (first, _) = people().await;
    let shared = key_file();
    saved(&app, &first, &provider("intern", URL, &key_file())).await;
    saved(&app, &first, &provider("eins", URL, &shared)).await;
    saved(&app, &first, &provider("zwei", ELSEWHERE, &key_file())).await;
    db::query!("UPDATE bi_llm_providers SET key_file = {shared} WHERE name = 'zwei'")
        .update()
        .await
        .unwrap();
    let now = laravel::now().timestamp();
    for kind in ["llm-intern", "llm-eins", "llm-zwei"] {
        db::query!(
            "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at)
             VALUES ({kind}, 'V2', {now}, {now})"
        )
        .update()
        .await
        .unwrap();
    }
    const UNSHARED: &str = "AND NOT EXISTS (SELECT 1 FROM bi_llm_providers AS other
                             WHERE other.key_file = provider.key_file AND other.id <> provider.id)";
    let migration = include_str!("../database/migrations/2026_12_23_120000_add_target_to_data_connections.rs");
    assert!(migration.contains(UNSHARED), "the migration stamps shared key files");
    db::query!(
        "UPDATE data_connections AS connection
            SET target = encode(sha256(convert_to(provider.base_url || chr(10) || provider.key_file, 'UTF8')), 'hex')
           FROM bi_llm_providers AS provider
          WHERE connection.kind = 'llm-' || provider.name
            AND NOT EXISTS (SELECT 1 FROM bi_llm_providers AS other
                             WHERE other.key_file = provider.key_file AND other.id <> provider.id)"
    )
    .update()
    .await
    .unwrap();
    let mut cleared = Vec::new();
    for kind in ["llm-intern", "llm-eins", "llm-zwei"] {
        cleared.push(connections::cleared(kind).await.unwrap());
    }
    assert_eq!(
        cleared,
        [InformationClass::V2, InformationClass::V1, InformationClass::V1]
    );
}
