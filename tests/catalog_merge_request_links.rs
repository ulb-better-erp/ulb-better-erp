//! The merge request of a catalog change (#834, follow-up of #339 and
//! #369): `gitlab.catalog.merge-request` sends data of one service to
//! GitLab, so it is held per service like every other transfer
//! (`links::held_for`): a service without a `gitlab` link, or one whose
//! data class is above the clearance of `gitlab`, waits in the outbox and
//! nothing reaches GitLab. The catalog read links a new entity from a
//! GitLab project to `gitlab` once, when it first stores it; a link a
//! person removed is not made again by the next read, a service whose
//! class may not move over `gitlab` gets none (a link is only made while
//! it may), and entities of a source other than GitLab get none.
//!
//! GitLab is the fake of `tests/fake_gitlab`, one per test, serving
//! gitlab-sync's recorded structure (team Web with projects 101 and 102,
//! Daten with 103) and the catalog's recorded files (101 holds the portal).

use app::bundles::gitlab_sync::models::GitLabGroupLink;
use app::bundles::software_catalog::change::{KIND, OPENED, PENDING};
use app::bundles::software_catalog::{CatalogChange, meta, store_source};
use app::models::User;
use app::org::OrgUnit;
use app::outbox::OutboxEntry;
use app::registry::Command;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

mod admission;
mod doors;
mod fake_gitlab;

const CATALOG: &str = "crates/bundles/software-catalog/recorded/catalog.json";
const PORTAL: &str = "component:default/portal";
const SHA: &str = "5f1c3a0b9d7e2468ac13579bdf02468ace13579b";
/// The portal as the change's delivery reads it from project 101.
const FILE: &str = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: portal\n  title: Webportal\n\
                    spec:\n  type: website\n  lifecycle: production\n  owner: web\n";

fn with_gitlab() -> Application {
    fake_gitlab::fresh(&["healthy", CATALOG])
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// Standard base64 with padding, as GitLab sends a blob.
fn base64(text: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let bytes = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * index)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

async fn unit(parent: &OrgUnit, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: Some(parent.id),
        kind_id: parent.kind_id,
        name: name
    })
    .await
    .expect("unit")
}

async fn group_link(unit: &OrgUnit, group: u64, path: &str, level: &str) {
    create!(GitLabGroupLink {
        org_unit_id: unit.id,
        group_id: group,
        group_path: path,
        level: level
    })
    .await
    .expect("group link");
}

/// The people of a test: who runs the read, who clears connections at
/// the root, who leads team Web (and so asks for changes of its entities).
struct Org {
    operator: User,
    clearer: User,
    lead: User,
    web: OrgUnit,
}

/// The department IT linked to `ulb/it`, its teams Web (group 11) and
/// Daten (group 12), and the people.
async fn org() -> Org {
    let root = admission::root().await;
    let department = unit(&root, "IT").await;
    let web = unit(&department, "Web").await;
    let data = unit(&department, "Daten").await;
    group_link(&department, 10, "ulb/it", "department").await;
    group_link(&data, 12, "ulb/it/data", "team").await;
    group_link(&web, 11, "ulb/it/web", "team").await;

    let operator = admission::member().await;
    app::roles::give_root_role(
        "GitLab-Betrieb",
        |entry| entry.key == "gitlab_sync.manage",
        operator.id,
        root.id,
    )
    .await
    .expect("role");
    let clearer = admission::member().await;
    app::roles::give_root_role(
        "Anbindungen",
        |entry| entry.key == CONNECTIONS_CLEAR,
        clearer.id,
        root.id,
    )
    .await
    .expect("role");
    let lead = User::factory().create().await.expect("account");
    create!(app::org::OrgUnitMember {
        org_unit_id: web.id,
        user_id: lead.id
    })
    .await
    .expect("member");
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, web.id)
        .await
        .expect("role");
    Org {
        operator,
        clearer,
        lead,
        web,
    }
}

/// Reads the catalog from GitLab through `software_catalog.sync`.
async fn sync(app: &Application, org: &Org) -> Value {
    let (status, report) = doors::rest(app, &org.operator, command("software_catalog.sync"), &json!({})).await;
    assert_eq!(status, 200, "{report}");
    report
}

/// Stores the extra information of the portal with data class `class`,
/// owned by team Web.
async fn set_class(org: &Org, class: &str) {
    let values = json!({
        "confidentiality_data": class,
        "confidentiality_code": "V1",
        "confidentiality_docs": "V1",
        "owning_unit": org.web.id,
    });
    meta::store(PORTAL, values.as_object().expect("map"))
        .await
        .expect("meta");
}

/// The `gitlab` links of `service` as `data_access.links.index` lists them.
async fn gitlab_links(app: &Application, org: &Org, service: &str) -> Vec<Value> {
    let (status, body) = doors::rest(
        app,
        &org.clearer,
        command("data_access.links.index"),
        &json!({ "kind": "gitlab", "service": service }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    body["links"].as_array().cloned().unwrap_or_default()
}

/// The rows of `data_connection_links` for `service`, whatever the kind.
async fn link_rows(service: &str) -> i64 {
    let rows: Option<i64> = db::query!("SELECT count(*) FROM data_connection_links WHERE service = {service}")
        .scalar()
        .await
        .expect("count");
    rows.unwrap_or_default()
}

/// Links the portal to `gitlab` the way a key holder does; `200` when the
/// read linked it already.
async fn link_portal(app: &Application, org: &Org) {
    let (status, body) = doors::rest(
        app,
        &org.clearer,
        command("data_access.links.store"),
        &json!({ "kind": "gitlab", "service": PORTAL }),
    )
    .await;
    assert!(status == 201 || status == 200, "link: {status} {body}");
}

/// Asks for a change of the portal's title; its number.
async fn ask_for_change(app: &Application, org: &Org) -> u64 {
    let input = json!({ "kind": "component", "namespace": "default", "name": "portal",
                        "fields": { "metadata.title": "Webportal der ULB" } });
    let (status, body) = doors::rest(app, &org.lead, command("software_catalog.change"), &input).await;
    assert_eq!(status, 202, "{body}");
    body["number"].as_u64().expect("number")
}

/// GitLab's answers for change `number` of the portal in project 101.
fn gitlab_takes(number: u64) {
    let fake = fake_gitlab::current();
    fake.answer(
        &format!(
            "GET /api/v4/projects/101/merge_requests?state=all&source_branch=catalog%2Fportal-{number}&per_page=100&page=1"
        ),
        200,
        json!([]),
    );
    fake.answer("GET /api/v4/projects/101", 200, json!({ "default_branch": "main" }));
    fake.answer(
        "GET /api/v4/projects/101/repository/tree?per_page=100&page=1",
        200,
        json!([{ "id": SHA, "name": "catalog-info.yaml", "type": "blob" }]),
    );
    fake.answer(
        &format!("GET /api/v4/projects/101/repository/blobs/{SHA}"),
        200,
        json!({ "size": FILE.len(), "encoding": "base64", "content": base64(FILE), "sha": SHA }),
    );
    fake.answer(
        "POST /api/v4/projects/101/repository/commits",
        201,
        json!({ "id": SHA }),
    );
    fake.answer(
        "POST /api/v4/projects/101/merge_requests",
        201,
        json!({ "iid": 4, "state": "opened", "description": format!("<!-- ulb:CAT-{number} -->"),
                "web_url": "https://git.example.test/ulb/it/web/portal/-/merge_requests/4" }),
    );
}

/// The writes GitLab got: branches, commits, merge requests.
fn writes_to_gitlab() -> Vec<String> {
    fake_gitlab::current()
        .seen()
        .into_iter()
        .filter(|seen| !seen.key.starts_with("GET "))
        .map(|seen| seen.key)
        .collect()
}

/// The outbox entry of the merge request of change `number`.
async fn entry_of(number: u64) -> OutboxEntry {
    let key = format!("{KIND}:CAT-{number}");
    OutboxEntry::query()
        .filter(OutboxEntry::dedupe_key.eq(key.as_str()))
        .first()
        .await
        .expect("query")
        .expect("the change has an outbox entry")
}

/// Delivers what is due and requires the merge request of change `number`
/// to be held: the entry waits with a reason naming `why`, the change
/// stays pending, GitLab gets no write.
async fn assert_held(number: u64, why: &str) {
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!(
        (report.done, report.retrying, report.failed),
        (0, 1, 0),
        "the merge request waits: {report:?}"
    );
    assert_eq!(writes_to_gitlab(), Vec::<String>::new(), "nothing goes to GitLab");
    let entry = entry_of(number).await;
    assert_eq!(entry.status, "pending");
    let error = entry.last_error.unwrap_or_default();
    assert!(
        error.starts_with("held:") && error.contains(why),
        "held with the reason `{why}`: {error}"
    );
    let row = CatalogChange::find(number).await.expect("query").expect("row");
    assert_eq!(row.state, PENDING);
    assert_eq!(row.merge_request_iid, None);
    assert!(
        row.problem.as_deref().is_some_and(|problem| problem.contains(why)),
        "the change says why it waits: {:?}",
        row.problem
    );
}

#[laravel::test(app = with_gitlab)]
async fn the_merge_request_of_a_service_without_a_gitlab_link_waits_in_the_outbox(app: Application) {
    let org = org().await;
    sync(&app, &org).await;
    // Whatever the read linked: the portal is not linked to GitLab.
    db::query!("DELETE FROM data_connection_links WHERE kind = 'gitlab' AND service = {PORTAL}")
        .update()
        .await
        .expect("unlink");
    let number = ask_for_change(&app, &org).await;
    gitlab_takes(number);
    assert_held(number, "not linked").await;
}

/// Stays green: a linked service of class V2 over `gitlab` cleared for
/// V2 is sent as before.
#[laravel::test(app = with_gitlab)]
async fn the_merge_request_of_a_linked_v2_service_is_opened(app: Application) {
    let org = org().await;
    sync(&app, &org).await;
    set_class(&org, "V2").await;
    link_portal(&app, &org).await;
    let number = ask_for_change(&app, &org).await;
    gitlab_takes(number);
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!((report.done, report.retrying, report.failed), (1, 0, 0), "{report:?}");
    let opened: Vec<String> = writes_to_gitlab()
        .into_iter()
        .filter(|key| key == "POST /api/v4/projects/101/merge_requests")
        .collect();
    assert_eq!(opened.len(), 1, "one merge request");
    let row = CatalogChange::find(number).await.expect("query").expect("row");
    assert_eq!((row.state.as_str(), row.merge_request_iid), (OPENED, Some(4)));
}

/// A held change goes out once the service is linked, and then no longer
/// says it waits.
#[laravel::test(app = with_gitlab)]
async fn a_held_merge_request_goes_out_once_linked_and_drops_its_reason(app: Application) {
    app.freeze_second();
    let org = org().await;
    sync(&app, &org).await;
    db::query!("DELETE FROM data_connection_links WHERE kind = 'gitlab' AND service = {PORTAL}")
        .update()
        .await
        .expect("unlink");
    let number = ask_for_change(&app, &org).await;
    gitlab_takes(number);
    assert_held(number, "not linked").await;
    link_portal(&app, &org).await;
    app.travel(1.hours());
    let report = app::outbox::deliver_due(10).await.expect("delivery");
    assert_eq!((report.done, report.retrying, report.failed), (1, 0, 0), "{report:?}");
    let row = CatalogChange::find(number).await.expect("query").expect("row");
    assert_eq!((row.state.as_str(), row.problem), (OPENED, None));
}

#[laravel::test(app = with_gitlab)]
async fn the_merge_request_of_a_linked_service_above_the_gitlab_clearance_waits(app: Application) {
    let org = org().await;
    sync(&app, &org).await;
    set_class(&org, "V2").await;
    link_portal(&app, &org).await;
    // The data class goes up after linking: V3 is above V2.
    set_class(&org, "V3").await;
    let number = ask_for_change(&app, &org).await;
    gitlab_takes(number);
    assert_held(number, "V3").await;
}

#[laravel::test(app = with_gitlab)]
async fn the_read_links_a_new_gitlab_entity_once_and_keeps_a_removal(app: Application) {
    let org = org().await;
    sync(&app, &org).await;
    let links = gitlab_links(&app, &org, PORTAL).await;
    assert_eq!(links.len(), 1, "the read links the new portal to gitlab: {links:?}");
    assert_eq!(links[0]["state"], "linked", "{links:?}");
    for other in ["system:default/auftritt", "resource:default/portal-db"] {
        assert_eq!(
            gitlab_links(&app, &org, other).await.len(),
            1,
            "every new entity of the file: {other}"
        );
    }

    // A person removes the link.
    let (status, body) = doors::rest(
        &app,
        &org.clearer,
        command("data_access.links.destroy"),
        &json!({ "kind": "gitlab", "service": PORTAL }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    // A new file in project 101 updates the known portal.
    let blob = "3333333333333333333333333333333333333333";
    let file = FILE.replace("title: Webportal", "title: Webportal neu");
    let fake = fake_gitlab::current();
    fake.answer(
        "GET /api/v4/projects/101/repository/tree?per_page=100&page=1",
        200,
        json!([{ "id": blob, "name": "catalog-info.yaml", "type": "blob", "path": "catalog-info.yaml", "mode": "100644" }]),
    );
    fake.answer(
        &format!("GET /api/v4/projects/101/repository/blobs/{blob}"),
        200,
        json!({ "size": file.len(), "encoding": "base64", "content": base64(&file), "sha": blob }),
    );
    assert_eq!(sync(&app, &org).await["read"], 1, "the new file is read");
    let (status, shown) = doors::rest(
        &app,
        &org.lead,
        command("software_catalog.show"),
        &json!({ "kind": "component", "namespace": "default", "name": "portal" }),
    )
    .await;
    assert_eq!(
        (status, shown["title"].clone()),
        (200, json!("Webportal neu")),
        "updated"
    );
    assert_eq!(
        gitlab_links(&app, &org, PORTAL).await,
        Vec::<Value>::new(),
        "an update does not make the removed link again"
    );
    let number = ask_for_change(&app, &org).await;
    gitlab_takes(number);
    assert_held(number, "not linked").await;
}

/// Only a read from GitLab links: entities of another source get none.
#[laravel::test(app = with_gitlab)]
async fn entities_of_a_non_gitlab_source_get_no_link(_app: Application) {
    let entities = ulb_bundle_software_catalog::read_file(FILE).expect("reads").entities;
    store_source("demo", &entities).await.expect("store");
    assert_eq!(link_rows(PORTAL).await, 0, "the demo source links nothing");
}

/// A link is made only while the class may move over the connection, as
/// `data_access.links.store` requires: a new V3 entity stays unlinked, so
/// lowering its class later opens nothing nobody made.
#[laravel::test(app = with_gitlab)]
async fn a_new_v3_entity_from_gitlab_gets_no_link_and_its_merge_request_waits(app: Application) {
    let org = org().await;
    // The extra information is there before the first read.
    set_class(&org, "V3").await;
    sync(&app, &org).await;
    let links = gitlab_links(&app, &org, PORTAL).await;
    assert_eq!(links.len(), 0, "a V3 service is not linked to gitlab: {links:?}");
    let number = ask_for_change(&app, &org).await;
    gitlab_takes(number);
    assert_held(number, "not linked").await;
}
