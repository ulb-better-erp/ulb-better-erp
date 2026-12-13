//! Demo set `core-roles`: the demo administrator becomes a member of the
//! root unit, whoever else is a member there and wherever else the
//! administrator works.

use app::identity::demo::{ADMIN, account};
use app::org::{OrgUnit, OrgUnitMember};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn members_of(unit: u64) -> Vec<u64> {
    OrgUnitMember::query()
        .filter(OrgUnitMember::org_unit_id.eq(unit))
        .get()
        .await
        .unwrap()
        .into_iter()
        .map(|member| member.user_id)
        .collect()
}

#[laravel::test]
async fn the_demo_admin_joins_the_root_unit_beside_other_members(app: Application) {
    app.command_args(["demo:seed", "--only", "core-org"])
        .await
        .assert_successful();
    let units = OrgUnit::all().await.unwrap();
    let root = units
        .iter()
        .find(|unit| unit.parent_id.is_none())
        .expect("a root unit")
        .id;
    let elsewhere = units
        .iter()
        .find(|unit| unit.parent_id.is_some())
        .expect("a unit below")
        .id;
    let admin = account(ADMIN).await.unwrap();
    let other = app::models::User::factory().create().await.unwrap();
    for (unit, user) in [(root, other.id), (elsewhere, admin.id)] {
        if !members_of(unit).await.contains(&user) {
            create!(OrgUnitMember {
                org_unit_id: unit,
                user_id: user
            })
            .await
            .unwrap();
        }
    }
    let admin_in_root = members_of(root).await.contains(&admin.id);
    if admin_in_root {
        // core-org placed the admin already: take it out to see core-roles add it.
        OrgUnitMember::query()
            .filter(OrgUnitMember::org_unit_id.eq(root) & OrgUnitMember::user_id.eq(admin.id))
            .delete()
            .await
            .unwrap();
    }

    for _ in 0..2 {
        app.command_args(["demo:seed", "--only", "core-roles"])
            .await
            .assert_successful();
        let members = members_of(root).await;
        assert_eq!(
            members.iter().filter(|user| **user == admin.id).count(),
            1,
            "{members:?}"
        );
        assert!(members.contains(&other.id));
    }
}
