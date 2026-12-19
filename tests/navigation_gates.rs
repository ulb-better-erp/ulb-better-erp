//! A navigation entry may be limited to the holders of a key (`NavGate`,
//! #369): the page `/data-connections` is for the holders of
//! `data_access.connections.clear`, and its entry is theirs too. Every
//! gate names an existing entry, so a gate cannot outlive its page.

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::navigation::{self, NavGate};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::model::create;
use laravel::testing::prelude::*;
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

const PAGE: &str = "/data-connections";

async fn hrefs(user: &User) -> Vec<String> {
    navigation::shown(user.id)
        .await
        .unwrap()
        .iter()
        .filter_map(|entry| entry["href"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn every_gate_names_an_entry() {
    let entries: Vec<&str> = navigation::entries().iter().map(|entry| entry.path).collect();
    let gates: Vec<&str> = inventory::iter::<NavGate>.into_iter().map(|gate| gate.path).collect();
    assert!(gates.contains(&PAGE), "{gates:?}");
    for gate in gates {
        assert!(entries.contains(&gate), "NavGate for `{gate}` names no NavEntry");
    }
}

#[laravel::test]
async fn the_entry_of_a_gated_page_is_shown_to_the_key_holders_only(app: Application) {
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
        name: "Anbindungen"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: CONNECTIONS_CLEAR
    })
    .await
    .unwrap();
    let holder = User::factory().create().await.unwrap();
    let other = User::factory().create().await.unwrap();
    for user in [&holder, &other] {
        create!(OrgUnitMember {
            org_unit_id: root.id,
            user_id: user.id
        })
        .await
        .unwrap();
    }
    create!(RoleAssignment {
        role_id: role.id,
        user_id: holder.id,
        org_unit_id: root.id
    })
    .await
    .unwrap();
    assert!(hrefs(&holder).await.contains(&PAGE.to_owned()));
    let others = hrefs(&other).await;
    assert!(!others.contains(&PAGE.to_owned()), "{others:?}");
    assert!(
        others.contains(&"/catalog".to_owned()),
        "ungated entries stay: {others:?}"
    );
    // The page behind the entry: the holder sees it, everyone else gets 403.
    app.get(PAGE)
        .acting_as(&holder)
        .await
        .assert_ok()
        .assert_inertia()
        .component("data-connections/Index");
    app.get(PAGE).acting_as(&other).await.assert_status(403);
}
