//! The lifecycle frame of a service (SLC-01, #679): which practices a
//! service offers by its phase and retirement, the `FitSM` process of each,
//! and the one gate every practice passes before it writes a record.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::registry::lifecycle::{self, Standing};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_service_catalog::lifecycle::Practice;
use ulb_bundle_service_catalog::phase::{Phase, Retirement};

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

async fn unit(parent: Option<&OrgUnit>, key: &str, isolated: bool, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: !isolated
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

/// A lead of team Ausleihe, a colleague in the team, and a member of an isolated institute, who
/// reads none of the team's private drafts.
struct Org {
    lending: OrgUnit,
    lead: User,
    colleague: User,
    outsider: User,
}

async fn org() -> Org {
    let root = unit(None, "directorate", false, "ULB").await;
    let lending = unit(Some(&root), "team", false, "Ausleihe").await;
    let institute = unit(Some(&root), "institute", true, "Institut").await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    Org {
        colleague: join(&lending).await,
        outsider: join(&institute).await,
        lead,
        lending,
    }
}

async fn draft(app: &Application, org: &Org) -> u64 {
    let input = json!({
        "owner_unit_id": org.lending.id,
        "values": { "name": "Fernleihe digital", "shortDescription": "Ein Dienst.", "visibilityLevel": "privat" },
    });
    let (status, body) = doors::rest(app, &org.lead, command("service_catalog.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

/// Puts service `id` into `phase` with `retirement`; until SLC-08 builds
/// the steps, only tests and demo data set the retirement.
async fn stand(id: u64, phase: Phase, retirement: Option<Retirement>) {
    let id = id.cast_signed();
    let phase = phase.key();
    let retirement = retirement.map(Retirement::key);
    laravel::db::query!("UPDATE services SET phase = {phase}, retirement = {retirement} WHERE id = {id}")
        .statement()
        .await
        .unwrap();
}

async fn practices(app: &Application, user: &User, id: u64) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("service_catalog.practices"),
        &json!({ "service": id }),
    )
    .await
}

/// The access of each practice by key.
async fn access(app: &Application, user: &User, id: u64) -> Vec<(String, String)> {
    let (status, body) = practices(app, user, id).await;
    assert_eq!(status, 200, "{body}");
    body["practices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["key"].as_str().unwrap().to_owned(),
                p["access"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn offered(list: &[(String, String)], access: &str) -> Vec<String> {
    list.iter()
        .filter(|(_, a)| a == access)
        .map(|(k, _)| k.clone())
        .collect()
}

#[laravel::test]
async fn before_operation_only_releases_changes_and_contracts_are_offered_req_slc_01_13_a304(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let list = access(&app, &org.lead, id).await;
    assert_eq!(list.len(), 8);
    assert_eq!(offered(&list, "write"), ["changes", "releases"], "phase 1");
    assert_eq!(offered(&list, "not_offered").len(), 6, "phase 1");
    for phase in [Phase::Concretise, Phase::Design, Phase::Implement] {
        stand(id, phase, None).await;
        let list = access(&app, &org.lead, id).await;
        assert_eq!(
            offered(&list, "write"),
            ["changes", "releases", "contracts"],
            "{phase:?}"
        );
        assert_eq!(offered(&list, "not_offered").len(), 5, "{phase:?}");
    }
}

#[laravel::test]
async fn in_operation_every_practice_is_offered_req_slc_01_14_859a(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    for retirement in [None, Some(Retirement::Announced)] {
        stand(id, Phase::Operate, retirement).await;
        let list = access(&app, &org.lead, id).await;
        assert_eq!(offered(&list, "write").len(), 8, "{retirement:?}: {list:?}");
    }
}

#[laravel::test]
async fn out_of_service_every_practice_is_read_only_req_slc_01_15_858c(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    stand(id, Phase::Operate, Some(Retirement::Retired)).await;
    let (status, body) = practices(&app, &org.lead, id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "Außer Betrieb");
    let list = access(&app, &org.lead, id).await;
    assert_eq!(offered(&list, "read_only").len(), 8, "{list:?}");
}

#[laravel::test]
async fn the_page_names_the_fitsm_process_of_each_practice_req_slc_01_21_791b(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let (status, body) = practices(&app, &org.lead, id).await;
    assert_eq!(status, 200, "{body}");
    let named: Vec<(&str, &str)> = body["practices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["label"].as_str().unwrap(), p["fitsm"].as_str().unwrap()))
        .collect();
    assert_eq!(
        named,
        [
            ("Changes", "Change Management (CHM)"),
            ("Probleme", "Problem Management (PM)"),
            ("Releases", "Release and Deployment Management (RDM)"),
            (
                "Status und Wartung",
                "Service Availability and Continuity Management (SACM)"
            ),
            ("Verträge", "Supplier Relationship Management (SUPPM)"),
            ("Reviews", "Continual Service Improvement (CSI)"),
            ("Stilllegung", "Service Portfolio Management (SPM)"),
            ("Wissen", "Incident and Service Request Management (ISRM)"),
        ]
    );
}

#[laravel::test]
async fn a_service_nobody_may_read_shows_no_practices(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    assert_eq!(practices(&app, &org.outsider, id).await.0, 404);
    assert_eq!(practices(&app, &org.lead, id + 1000).await.0, 404);
}

#[laravel::test]
async fn an_announced_end_is_the_one_open_matter_of_retirement(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let count = |body: &Value| body["practices"][6]["count"]["open"].clone();
    let (_, body) = practices(&app, &org.lead, id).await;
    assert_eq!(body["practices"][6]["key"], "retirement");
    assert_eq!(count(&body), json!(0));
    assert_eq!(body["practices"][0]["count"], Value::Null, "changes are not built yet");
    stand(id, Phase::Operate, Some(Retirement::Announced)).await;
    let (_, body) = practices(&app, &org.lead, id).await;
    assert_eq!(count(&body), json!(1));
    assert_eq!(body["status"], "Abgekündigt");
}

/// The gate every practice passes before it writes (SLC-01.12, SLC-01.16):
/// unreadable 404, a practice the phase does not offer and a service out
/// of service 422, otherwise where the service stands.
#[laravel::test]
async fn every_write_passes_the_one_gate(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    let refused = |result: laravel::Result<Standing>| result.expect_err("refused").status().as_u16();
    let message = |result: laravel::Result<Standing>| result.expect_err("refused").to_string();
    assert!(
        message(lifecycle::admit(org.lead.id, id, Practice::Reviews).await).contains("erst in einer späteren Phase")
    );
    assert_eq!(
        refused(lifecycle::admit(org.outsider.id, id, Practice::Changes).await),
        404
    );
    assert_eq!(
        refused(lifecycle::admit(org.lead.id, id + 1000, Practice::Changes).await),
        404
    );
    assert_eq!(refused(lifecycle::admit(org.lead.id, id, Practice::Reviews).await), 422);
    let standing = lifecycle::admit(org.lead.id, id, Practice::Changes).await.unwrap();
    assert_eq!(
        standing,
        Standing {
            phase: Phase::Idea,
            retirement: None
        }
    );
    stand(id, Phase::Operate, Some(Retirement::Retired)).await;
    for practice in Practice::ALL {
        assert_eq!(
            refused(lifecycle::admit(org.lead.id, id, practice).await),
            422,
            "{practice:?}"
        );
    }
    stand(id, Phase::Operate, Some(Retirement::Announced)).await;
    let standing = lifecycle::admit(org.lead.id, id, Practice::Reviews).await.unwrap();
    assert_eq!(standing.retirement, Some(Retirement::Announced));
    app::registry::set_switch("service-catalog", 0, false).await.unwrap();
    assert_eq!(
        refused(lifecycle::admit(org.lead.id, id, Practice::Reviews).await),
        404,
        "the catalog is off"
    );
    assert_eq!(lifecycle::standing(org.lead.id, id).await.unwrap(), None);
}

async fn flag(prefix: &str, number: u64, by: &User) {
    let (now, by) = (laravel::now().timestamp(), by.id);
    laravel::db::query!(
        "INSERT INTO v4_flags (artifact_prefix, artifact_number, state, flagged_by, created_at, updated_at)
         VALUES ({prefix}, {number}, 'flagged', {by}, {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
}

/// Whether the gate and the catalog's page both let `user` read `id`.
async fn sight(app: &Application, user: &User, id: u64) -> (bool, bool) {
    let gate = lifecycle::standing(user.id, id).await.unwrap().is_some();
    let page = practices(app, user, id).await.0 == 200;
    (gate, page)
}

/// The gate sees a service exactly as the catalog does: a service flagged
/// "möglicherweise V4" and one of a hidden unit are unknown to both.
#[laravel::test]
async fn the_gate_and_the_catalog_agree_on_who_reads_a_service(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    assert_eq!(sight(&app, &org.colleague, id).await, (true, true));
    assert_eq!(sight(&app, &org.outsider, id).await, (false, false));
    flag("SV", id, &org.lead).await;
    assert_eq!(sight(&app, &org.colleague, id).await, (false, false), "flagged V4");
    let other = draft(&app, &org).await;
    assert_eq!(sight(&app, &org.colleague, other).await, (true, true));
    flag("ORG", org.lending.id, &org.lead).await;
    assert_eq!(sight(&app, &org.colleague, other).await, (false, false), "hidden unit");
}

/// Counts of a practice include only services the viewer reads.
#[laravel::test]
async fn a_count_leaves_out_services_the_viewer_does_not_read(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    stand(id, Phase::Operate, Some(Retirement::Announced)).await;
    let retirement = lifecycle::practices()
        .into_iter()
        .find(|p| p.key == "retirement")
        .unwrap();
    assert_eq!((retirement.count)(org.lead.id, vec![id]).await.unwrap()[&id].open, 1);
    assert!((retirement.count)(org.outsider.id, vec![id]).await.unwrap().is_empty());
}

/// The records of every practice name their service by a NOT NULL
/// reference to `services(id)`; the start check sees only the declaration,
/// this check the table. Empty until the first practice with records is
/// built (SLC-02).
#[laravel::test]
async fn every_practice_with_records_names_a_mandatory_service(_app: Application) {
    for entry in lifecycle::practices() {
        let Some(records) = &entry.records else { continue };
        let table = records.table;
        let column = records.service_column;
        let rows: Option<i64> = laravel::db::query!(
            "SELECT count(*) FROM information_schema.columns c
               JOIN information_schema.key_column_usage k ON k.table_name = c.table_name AND k.column_name = c.column_name
               JOIN information_schema.referential_constraints r ON r.constraint_name = k.constraint_name
               JOIN information_schema.constraint_column_usage u ON u.constraint_name = r.unique_constraint_name
              WHERE c.table_schema = current_schema() AND c.table_name = {table} AND c.column_name = {column} AND c.is_nullable = 'NO'
                AND u.table_name = 'services' AND u.column_name = 'id'"
        )
        .scalar()
        .await
        .unwrap();
        assert_eq!(
            rows,
            Some(1),
            "practice `{}`: {table}.{column} must be a NOT NULL reference to services(id)",
            entry.key
        );
    }
    let keys: Vec<&str> = lifecycle::practices().iter().map(|p| p.key).collect();
    assert!(keys.contains(&"retirement"), "{keys:?}");
}

/// A database error is no refusal: the gate passes it on as such, and does
/// not turn it into "no such service" (404).
#[laravel::test]
async fn a_database_error_in_the_gate_is_no_missing_service(app: Application) {
    let org = org().await;
    let id = draft(&app, &org).await;
    // The sight of the catalog reads the org tree after the service row.
    laravel::db::query!("ALTER TABLE org_units RENAME TO org_units_away")
        .statement()
        .await
        .unwrap();
    let result = lifecycle::admit(org.lead.id, id, Practice::Changes).await;
    laravel::db::query!("ALTER TABLE org_units_away RENAME TO org_units")
        .statement()
        .await
        .unwrap();
    let status = result.expect_err("a database error").status().as_u16();
    assert!((500..600).contains(&status), "no refusal: {status}");
}
