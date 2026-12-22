//! The confidentiality class of each ERP artefact (CLS-02, #707):
//! requirements and tickets carry a class, defaulting to the docs class of
//! the catalog service they name, else V2; whoever may edit raises it, and
//! below the default it is refused until four eyes exist (CLS-02.7). Zone N
//! admits no V3 artefact; reading V3 ones is tested in zone V3.

mod doors;

use app::bundles::gitlab_sync::models::GitLabGroupLink;
use app::bundles::software_catalog::store_source;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_bundle_software_catalog::read_file;

struct Org {
    lead: User,
    member: User,
    space: Space,
    team: OrgUnit,
}

async fn unit(parent: Option<&OrgUnit>, key: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: key == "team"
    })
    .await
    .unwrap();
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: key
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

/// A team with its space and open desk, its lead and a member without a
/// role; the catalog holds `component:default/opac`, docs class V1.
async fn org(app: &Application) -> Org {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await
    .unwrap();
    let text = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: opac\n\
                spec:\n  type: website\n  lifecycle: production\n  owner: team\n";
    store_source("gitlab:1", &read_file(text).unwrap().entities)
        .await
        .unwrap();
    let mut values = Map::new();
    for (key, class) in [
        ("confidentiality_data", "V2"),
        ("confidentiality_code", "V1"),
        ("confidentiality_docs", "V1"),
        ("confidentiality_kpi", "V1"),
    ] {
        values.insert(key.to_owned(), json!(class));
    }
    values.insert("owning_unit".to_owned(), json!(team.id));
    app::bundles::software_catalog::meta::store("component:default/opac", &values)
        .await
        .unwrap();
    let desk = json!({ "space_id": space.id, "name": "Hilfe", "open": true });
    let (status, body) = call(app, &lead, "tickets.desk.update", &desk).await;
    assert_eq!(status, 200, "{body}");
    Org {
        member: join(&team).await,
        lead,
        space,
        team,
    }
}

fn command(name: &str) -> &'static app::registry::Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// `name` through both doors; they must answer alike.
async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    if command(name).method == app::registry::Method::Get {
        let mcp = doors::tool(app, user, command(name), input).await;
        assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    }
    rest
}

async fn requirement(app: &Application, org: &Org, extra: &Value) -> (u16, Value) {
    let mut input = json!({
        "space_id": org.space.id,
        "title": "Merkliste",
        "sections": [{ "key": "1", "heading": "Ziel", "text": "Titel merken." }],
    });
    for (key, value) in extra.as_object().unwrap() {
        input[key] = value.clone();
    }
    call(app, &org.lead, "requirements.store", &input).await
}

async fn ticket(app: &Application, user: &User, extra: &Value) -> (u16, Value) {
    let (_, desks) = call(app, user, "tickets.desks.list", &json!({})).await;
    assert!(desks[0]["id"].is_u64(), "{desks}");
    let mut input = json!({ "desk_id": desks[0]["id"], "subject": "Login", "body": "Geht nicht." });
    for (key, value) in extra.as_object().unwrap() {
        input[key] = value.clone();
    }
    call(app, user, "tickets.store", &input).await
}

#[laravel::test]
async fn a_requirement_carries_a_class_from_its_service_or_v2_req_cls_02_1_b7b8(app: Application) {
    let org = org(&app).await;
    let (status, plain) = requirement(&app, &org, &json!({})).await;
    assert_eq!(status, 201, "{plain}");
    assert_eq!(plain["class"]["class"], "V2", "without a service: V2");
    assert_eq!(plain["class"]["default_class"], "V2");
    let (status, named) = requirement(&app, &org, &json!({ "service": "Component:default/OPAC" })).await;
    assert_eq!(status, 201, "{named}");
    assert_eq!(named["class"]["class"], "V1", "the service's docs class");
    assert_eq!(named["class"]["service"], "component:default/opac");
    let (_, raised) = requirement(
        &app,
        &org,
        &json!({ "service": "component:default/opac", "class": "V2" }),
    )
    .await;
    assert_eq!(raised["class"]["class"], "V2");
    assert_eq!(raised["class"]["default_class"], "V1");
    let (status, body) = requirement(&app, &org, &json!({ "class": "V1" })).await;
    assert_eq!(status, 422, "below the default V2: {body}");
    let (status, body) = requirement(&app, &org, &json!({ "class": "V3" })).await;
    assert_eq!(status, 422, "zone N admits no V3 artefact: {body}");
    let (status, body) = requirement(&app, &org, &json!({ "service": "component:default/missing" })).await;
    assert_eq!(status, 422, "an unknown service: {body}");
    let (_, list) = call(&app, &org.lead, "requirements.index", &json!({})).await;
    let mut classes: Vec<&str> = list["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["class"].as_str().unwrap())
        .collect();
    classes.sort_unstable();
    assert_eq!(classes, ["V1", "V2", "V2"], "{list}");
}

#[laravel::test]
async fn a_ticket_carries_a_class_from_its_service_or_v2_req_cls_02_2_c48f(app: Application) {
    let org = org(&app).await;
    let (status, plain) = ticket(&app, &org.member, &json!({})).await;
    assert_eq!(status, 201, "{plain}");
    assert_eq!(plain["class"]["class"], "V2");
    let (status, named) = ticket(&app, &org.member, &json!({ "service": "component:default/opac" })).await;
    assert_eq!(status, 201, "{named}");
    assert_eq!(named["class"]["class"], "V1");
    assert_eq!(named["class"]["default_class"], "V1");
    let (status, body) = ticket(&app, &org.member, &json!({ "class": "V1" })).await;
    assert_eq!(status, 422, "below the default V2: {body}");
    let (status, body) = ticket(&app, &org.member, &json!({ "service": "nothing" })).await;
    assert_eq!(status, 422, "no catalog reference: {body}");
    let (_, page) = call(&app, &org.lead, "tickets.list", &json!({ "space_id": org.space.id })).await;
    let mut classes: Vec<&str> = page["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["class"].as_str().unwrap())
        .collect();
    classes.sort_unstable();
    assert_eq!(classes, ["V1", "V2"], "{page}");
}

#[laravel::test]
async fn whoever_may_edit_raises_the_class_at_once_req_cls_02_6_de76(app: Application) {
    let org = org(&app).await;
    let (_, created) = requirement(&app, &org, &json!({ "service": "component:default/opac" })).await;
    let reference = created["ref"].as_str().unwrap().to_owned();
    let raise = |class: &str| json!({ "reference": reference, "class": class });
    let (status, body) = call(&app, &org.lead, "references.class.update", &raise("V2")).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["class"]["class"], "V2");
    let (_, shown) = call(
        &app,
        &org.lead,
        "requirements.show",
        &json!({ "requirement_id": created["id"] }),
    )
    .await;
    assert_eq!(shown["class"]["class"], "V2", "applied at once, no approval");
    let (status, body) = call(&app, &org.lead, "references.class.update", &raise("V1")).await;
    assert_eq!(status, 200, "back to the default V1 is no lowering below it: {body}");
    let (status, _) = call(&app, &org.member, "references.class.update", &raise("V2")).await;
    assert_eq!(status, 403, "a member who may not edit");
    let (_, plain) = requirement(&app, &org, &json!({})).await;
    let below = json!({ "reference": plain["ref"], "class": "V1" });
    let (status, body) = call(&app, &org.lead, "references.class.update", &below).await;
    assert_eq!(status, 422, "below the default waits for four eyes: {body}");
    let (status, body) = call(&app, &org.lead, "references.class.update", &raise("V3")).await;
    assert_eq!(status, 422, "zone N admits no V3: {body}");
    let missing = json!({ "reference": "REQ-999999", "class": "V2" });
    assert_eq!(call(&app, &org.lead, "references.class.update", &missing).await.0, 404);
    let unclassed = json!({ "reference": "WI-1", "class": "V2" });
    assert_eq!(
        call(&app, &org.lead, "references.class.update", &unclassed).await.0,
        404
    );
    // A ticket: its team raises it, its requester does not.
    let (_, asked) = ticket(&app, &org.member, &json!({})).await;
    let ticket_ref = json!({ "reference": asked["ref"], "class": "V2" });
    assert_eq!(
        call(&app, &org.member, "references.class.update", &ticket_ref).await.0,
        403
    );
    let (status, body) = call(&app, &org.lead, "references.class.update", &ticket_ref).await;
    assert_eq!(status, 200, "{body}");
}

#[laravel::test]
async fn an_artefact_without_a_class_row_is_v2_and_raising_stores_it(app: Application) {
    let org = org(&app).await;
    let (_, created) = requirement(&app, &org, &json!({})).await;
    let id = created["id"].as_u64().unwrap();
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'REQ' AND artifact_number = {id}")
        .statement()
        .await
        .unwrap();
    let (_, shown) = call(&app, &org.lead, "requirements.show", &json!({ "requirement_id": id })).await;
    assert_eq!(shown["class"]["class"], "V2");
    assert_eq!(shown["class"]["default_class"], "V2");
    let lower = json!({ "reference": created["ref"], "class": "V1" });
    assert_eq!(call(&app, &org.lead, "references.class.update", &lower).await.0, 422);
    let same = json!({ "reference": created["ref"], "class": "V2" });
    let (status, body) = call(&app, &org.lead, "references.class.update", &same).await;
    assert_eq!(status, 200, "{body}");
    let rows: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM artifact_classes WHERE artifact_prefix = 'REQ' AND artifact_number = {id}"
    )
    .scalar()
    .await
    .unwrap();
    assert_eq!(rows, Some(1));
}

#[laravel::test]
async fn a_service_whose_docs_class_this_zone_does_not_admit_is_refused(app: Application) {
    let org = org(&app).await;
    let mut values = app::bundles::software_catalog::meta::values_of("component:default/opac")
        .await
        .unwrap();
    values.insert("confidentiality_docs".to_owned(), json!("V3"));
    app::bundles::software_catalog::meta::store("component:default/opac", &values)
        .await
        .unwrap();
    let (status, body) = requirement(&app, &org, &json!({ "service": "component:default/opac" })).await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("docs class V3"), "{body}");
}

/// A row above V2 that reached the table without a door (a backup, a
/// raised space) hides the artefact from whoever lacks the clearance: the
/// member without a role reads the V2 requirement, not the V3 one.
#[laravel::test]
async fn a_stored_v3_row_hides_the_artefact_from_whoever_lacks_the_clearance(app: Application) {
    let org = org(&app).await;
    let (_, created) = requirement(&app, &org, &json!({})).await;
    let id = created["id"].as_u64().unwrap();
    let show = json!({ "requirement_id": id });
    let (status, body) = call(&app, &org.member, "requirements.show", &show).await;
    assert_eq!(status, 200, "{body}");
    laravel::db::query!(
        "UPDATE artifact_classes SET class = 'V3' WHERE artifact_prefix = 'REQ' AND artifact_number = {id}"
    )
    .statement()
    .await
    .unwrap();
    let (status, body) = call(&app, &org.member, "requirements.show", &show).await;
    assert_eq!(status, 404, "{body}");
    let hidden = app::references::classes::hidden(org.member.id, "REQ", &[id])
        .await
        .unwrap();
    assert!(hidden.contains(&id), "{hidden:?}");
}

/// The requester reads their own ticket whatever its class: a V3 row hides
/// it from nobody who asked for it.
#[laravel::test]
async fn the_requester_reads_their_own_ticket_at_any_class(app: Application) {
    let org = org(&app).await;
    let (status, opened) = ticket(&app, &org.member, &json!({})).await;
    assert_eq!(status, 201, "{opened}");
    let id = opened["id"].as_u64().unwrap();
    laravel::db::query!(
        "UPDATE artifact_classes SET class = 'V3' WHERE artifact_prefix = 'TK' AND artifact_number = {id}"
    )
    .statement()
    .await
    .unwrap();
    // Over REST: behind the MCP door a V3 artefact stays hidden (CLS-02.11).
    let show = json!({ "ticket_id": id });
    let (status, body) = doors::rest(&app, &org.member, command("tickets.show"), &show).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = doors::tool(&app, &org.member, command("tickets.show"), &show).await;
    assert_eq!(status, 404, "behind the MCP door even the requester: {body}");
    let hidden = app::references::classes::hidden(org.member.id, "TK", &[id])
        .await
        .unwrap();
    assert!(hidden.is_empty(), "{hidden:?}");
}

/// A puller without the V3 clearance on the team never takes a V3 ticket;
/// the same ticket at V2 is the next one pulled (CLS-02.9).
#[laravel::test]
async fn a_v3_ticket_is_pulled_only_by_whoever_is_cleared(app: Application) {
    let org = org(&app).await;
    let (status, opened) = ticket(&app, &org.member, &json!({})).await;
    assert_eq!(status, 201, "{opened}");
    let id = opened["id"].as_u64().unwrap();
    let set = |class: &'static str| async move {
        laravel::db::query!(
            "UPDATE artifact_classes SET class = {class} WHERE artifact_prefix = 'TK' AND artifact_number = {id}"
        )
        .statement()
        .await
        .unwrap();
    };
    set("V3").await;
    let pull = json!({ "space_id": org.space.id });
    // The lead holds the V3 clearance, which only a zone admitting V3 grants.
    let lead_cleared = app::zones::ZONE.admits(ulb_core::InformationClass::V3);
    if !lead_cleared {
        let (status, body) = doors::rest(&app, &org.lead, command("tickets.pull"), &pull).await;
        assert_eq!(status, 404, "a V3 ticket for an uncleared puller: {body}");
        set("V2").await;
    }
    let (status, body) = doors::rest(&app, &org.lead, command("tickets.pull"), &pull).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["ticket_id"], json!(id), "{body}");
}

#[laravel::test]
async fn a_wiki_page_carries_a_class_from_its_service_or_v2_req_cls_02_3_db55(app: Application) {
    let org = org(&app).await;
    create!(GitLabGroupLink {
        org_unit_id: org.team.id,
        group_id: 11_u64,
        group_path: "ulb/team",
        level: "team"
    })
    .await
    .unwrap();
    let write = |title: &str, extra: Value| {
        let mut input = json!({ "space_id": org.space.id, "title": title, "content": "Text." });
        for (key, value) in extra.as_object().unwrap() {
            input[key] = value.clone();
        }
        input
    };
    let (status, plain) = call(&app, &org.lead, "wiki.store", &write("Start", json!({}))).await;
    assert_eq!(status, 201, "{plain}");
    assert_eq!(plain["class"]["class"], "V2", "without a service: V2");
    let (status, named) = call(
        &app,
        &org.lead,
        "wiki.store",
        &write("Katalog", json!({ "service": "component:default/opac" })),
    )
    .await;
    assert_eq!(status, 201, "{named}");
    assert_eq!(named["class"]["class"], "V1", "the service's docs class");
    let (status, body) = call(&app, &org.lead, "wiki.store", &write("Tief", json!({ "class": "V1" }))).await;
    assert_eq!(status, 422, "below the default V2: {body}");
    let (_, index) = call(&app, &org.lead, "wiki.index", &json!({ "space_id": org.space.id })).await;
    let mut classes: Vec<&str> = index["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| page["class"].as_str().unwrap())
        .collect();
    classes.sort_unstable();
    assert_eq!(classes, ["V1", "V2"], "{index}");
    // Raised by an editor; a page lives in GitLab (cleared to V2), so not above V2.
    let raise = |class: &str| json!({ "reference": format!("WIKI-{}", named["id"]), "class": class });
    let (status, body) = call(&app, &org.lead, "references.class.update", &raise("V2")).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        call(&app, &org.member, "references.class.update", &raise("V2")).await.0,
        403
    );
    let (status, body) = call(&app, &org.lead, "references.class.update", &raise("V3")).await;
    assert_eq!(status, 422, "{body}");
}

/// A space stored as V3 (a backup, a raise in zone V3) is hidden from
/// whoever lacks the V3 clearance on its team: listed and shown at V2, not
/// at V3.
#[laravel::test]
async fn a_v3_space_is_hidden_from_whoever_lacks_the_clearance(app: Application) {
    let org = org(&app).await;
    let show = json!({ "space_id": org.space.id });
    let (status, listed) = call(&app, &org.member, "spaces.index", &json!({})).await;
    assert_eq!(status, 200, "{listed}");
    assert!(listed.to_string().contains("Discovery"), "{listed}");
    assert_eq!(call(&app, &org.member, "spaces.show", &show).await.0, 200);
    let id = org.space.id;
    laravel::db::query!("UPDATE spaces SET class = 'V3' WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let (status, listed) = call(&app, &org.member, "spaces.index", &json!({})).await;
    assert_eq!(status, 200, "{listed}");
    assert!(
        !listed.to_string().contains("Discovery"),
        "the V3 space is left out: {listed}"
    );
    let (status, body) = call(&app, &org.member, "spaces.show", &show).await;
    assert_eq!(status, 404, "{body}");
}

/// GitLab is cleared up to V2: a V3 space has no wiki, a V2 space has one.
#[laravel::test]
async fn only_a_space_up_to_v2_has_a_gitlab_wiki(app: Application) {
    let org = org(&app).await;
    assert!(!app::bundles::wiki::secret_space(&org.space));
    assert!(app::bundles::wiki::refuse_secret_space(&org.space).is_ok());
    let mut secret = org.space.clone();
    secret.class = "V3".to_owned();
    assert!(app::bundles::wiki::secret_space(&secret));
    let refused = app::bundles::wiki::refuse_secret_space(&secret).unwrap_err();
    assert_eq!(refused.status().as_u16(), 422);
}

/// Raising a space raises every artefact in it to at least the new class,
/// its default too; nothing is lowered.
#[laravel::test]
async fn raising_a_space_raises_what_lies_in_it(app: Application) {
    let org = org(&app).await;
    let (_, low) = requirement(&app, &org, &json!({ "service": "component:default/opac" })).await;
    assert_eq!(low["class"]["class"], "V1", "{low}");
    let low = low["id"].as_u64().unwrap();
    app::references::classes::raise_space(org.space.id, ulb_core::InformationClass::V2)
        .await
        .unwrap();
    let (_, shown) = call(&app, &org.lead, "requirements.show", &json!({ "requirement_id": low })).await;
    assert_eq!(shown["class"]["class"], "V2", "{shown}");
    assert_eq!(shown["class"]["default_class"], "V2", "{shown}");
    app::references::classes::raise_space(org.space.id, ulb_core::InformationClass::V1)
        .await
        .unwrap();
    let (_, shown) = call(&app, &org.lead, "requirements.show", &json!({ "requirement_id": low })).await;
    assert_eq!(shown["class"]["class"], "V2", "never lowered: {shown}");
}

/// An artefact without a class row in a V3 space is V3: the space decides
/// where no row does.
#[laravel::test]
async fn a_row_less_artefact_in_a_v3_space_is_v3(app: Application) {
    let org = org(&app).await;
    let (_, created) = requirement(&app, &org, &json!({})).await;
    let id = created["id"].as_u64().unwrap();
    let space = org.space.id;
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'REQ' AND artifact_number = {id}")
        .statement()
        .await
        .unwrap();
    laravel::db::query!("UPDATE spaces SET class = 'V3' WHERE id = {space}")
        .statement()
        .await
        .unwrap();
    let classes = app::references::classes::classes_of("REQ", &[id]).await.unwrap();
    assert_eq!(classes.get(&id), Some(&ulb_core::InformationClass::V3));
    let hidden = app::references::classes::hidden(org.member.id, "REQ", &[id])
        .await
        .unwrap();
    assert!(hidden.contains(&id), "{hidden:?}");
}

/// The MCP door hides what lies above its clearance: held down to V1, a V2
/// requirement is unknown over MCP and stays readable over REST.
#[laravel::test]
async fn an_mcp_door_held_at_v1_hides_v2_artefacts(app: Application) {
    let org = org(&app).await;
    let (_, created) = requirement(&app, &org, &json!({})).await;
    let show = json!({ "requirement_id": created["id"] });
    assert_eq!(call(&app, &org.lead, "requirements.show", &show).await.0, 200);
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) \
         VALUES ('mcp-client', 'V1', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
    let (status, body) = doors::tool(&app, &org.lead, command("requirements.show"), &show).await;
    assert_eq!(status, 404, "{body}");
    let (status, body) = doors::rest(&app, &org.lead, command("requirements.show"), &show).await;
    assert_eq!(status, 200, "{body}");
}

/// Raising a space through its door raises what lies in it; a change that
/// keeps the class (a new name) raises nothing.
#[laravel::test]
async fn only_a_raised_space_raises_its_artefacts(app: Application) {
    let org = org(&app).await;
    let (_, low) = requirement(&app, &org, &json!({ "service": "component:default/opac" })).await;
    assert_eq!(low["class"]["class"], "V1", "{low}");
    let show = json!({ "requirement_id": low["id"] });
    let id = org.space.id;
    let (status, body) = call(
        &app,
        &org.lead,
        "spaces.update",
        &json!({ "space_id": id, "name": "Neu" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, shown) = call(&app, &org.lead, "requirements.show", &show).await;
    assert_eq!(shown["class"]["class"], "V1", "a new name raises nothing: {shown}");
    laravel::db::query!("UPDATE spaces SET class = 'V1' WHERE id = {id}")
        .statement()
        .await
        .unwrap();
    let (status, body) = call(
        &app,
        &org.lead,
        "spaces.update",
        &json!({ "space_id": id, "class": "V2" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, shown) = call(&app, &org.lead, "requirements.show", &show).await;
    assert_eq!(shown["class"]["class"], "V2", "raised with its space: {shown}");
}

/// Who submitted a requirement through the intake reads that one at any
/// class, not every requirement of the space.
#[laravel::test]
async fn a_submitter_reads_only_their_own_requirement_at_v3(app: Application) {
    let org = org(&app).await;
    let intake = json!({ "space_id": org.space.id, "name": "Eingang", "open": true });
    let (status, intake) = call(&app, &org.lead, "requirements.intake.update", &intake).await;
    assert_eq!(status, 200, "{intake}");
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let submit = json!({ "intake_id": intake["id"], "title": "Wunsch", "sections": sections });
    let (status, own) = call(&app, &org.member, "requirements.submit", &submit).await;
    assert_eq!(status, 201, "{own}");
    let (_, other) = requirement(&app, &org, &json!({})).await;
    let (own, other) = (own["id"].as_u64().unwrap(), other["id"].as_u64().unwrap());
    laravel::db::query!("UPDATE artifact_classes SET class = 'V3' WHERE artifact_prefix = 'REQ'")
        .statement()
        .await
        .unwrap();
    let hidden = app::references::classes::hidden(org.member.id, "REQ", &[own, other])
        .await
        .unwrap();
    assert_eq!(hidden.into_iter().collect::<Vec<_>>(), [other]);
}

#[laravel::test]
async fn lowering_below_the_default_waits_for_a_second_person_and_names_a_reason_req_cls_02_7_47c5(app: Application) {
    let org = org(&app).await;
    let second = join(&org.team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, second.id, org.team.id)
        .await
        .unwrap();
    let (_, created) = requirement(&app, &org, &json!({})).await;
    let reference = created["ref"].as_str().unwrap().to_owned();
    let only = json!({ "reference": reference });
    let class = || async {
        let (_, shown) = call(
            &app,
            &org.member,
            "requirements.show",
            &json!({ "requirement_id": created["id"] }),
        )
        .await;
        shown["class"]["class"].clone()
    };
    // Without a reason: refused. With one: it waits, the class stays.
    let lower = |reason: &str| json!({ "reference": reference, "class": "V1", "reason": reason });
    let without = json!({ "reference": reference, "class": "V1" });
    let (status, body) = call(&app, &org.lead, "references.class.update", &without).await;
    assert_eq!(status, 422, "{body}");
    let (status, body) = call(&app, &org.lead, "references.class.update", &lower("  ")).await;
    assert_eq!(status, 422, "a blank reason is none: {body}");
    let (status, body) = call(&app, &org.lead, "references.class.update", &lower(&"x".repeat(1001))).await;
    assert_eq!(status, 422, "at most 1000 characters: {body}");
    let (status, body) = call(&app, &org.lead, "references.class.update", &lower(&"x".repeat(1000))).await;
    assert_eq!(status, 200, "1000 characters are fine: {body}");
    let (status, body) = call(&app, &org.lead, "references.class.withdraw", &only).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &app,
        &org.lead,
        "references.class.update",
        &lower("Nur Titel, keine Daten"),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(class().await, "V2", "nothing changes before the approval");
    // Who may edit reads the request: what, why and whether they asked.
    let (status, read) = call(&app, &second, "references.class.request", &only).await;
    assert_eq!(status, 200, "{read}");
    let waiting = &read["waiting"];
    assert_eq!(waiting["class"], "V1");
    assert_eq!(waiting["reason"], "Nur Titel, keine Daten");
    assert!(waiting.get("requested_by").is_none(), "names no person: {waiting}");
    assert_eq!(waiting["own"], false);
    let (_, mine) = call(&app, &org.lead, "references.class.request", &only).await;
    assert_eq!(mine["waiting"]["own"], true);
    let (status, _) = call(&app, &org.member, "references.class.request", &only).await;
    assert_eq!(status, 403, "a reader who may not edit sees no request");
    let (status, _) = call(&app, &second, "references.class.update", &lower("Noch einmal")).await;
    assert_eq!(status, 409, "one lowering waits at a time");
    // Not the person who asked, not someone who may not edit, and only
    // the request the approver read.
    let id = waiting["id"].as_u64().unwrap();
    let approve = |id: u64| json!({ "reference": reference, "request_id": id });
    let (status, _) = call(&app, &org.lead, "references.class.approve", &approve(id)).await;
    assert_eq!(status, 403, "four eyes: not the person who asked");
    let (status, _) = call(&app, &org.member, "references.class.approve", &approve(id)).await;
    assert_eq!(status, 403, "only who may edit approves");
    let (status, _) = call(&app, &second, "references.class.approve", &approve(id + 1)).await;
    assert_eq!(status, 409, "another request than the one read");
    assert_eq!(class().await, "V2");
    let (status, body) = call(&app, &second, "references.class.approve", &approve(id)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(class().await, "V1");
    assert_eq!(body["class"]["default_class"], "V2", "the default stays the bound");
    let (_, read) = call(&app, &second, "references.class.request", &only).await;
    assert!(read["waiting"].is_null(), "{read}");
    let (who, why): (Option<i64>, Option<String>) =
        laravel::db::query!("SELECT decided_by, reason FROM artifact_class_requests WHERE status = 'approved'")
            .select_as::<(Option<i64>, Option<String>)>()
            .await
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
    assert_eq!(
        who,
        Some(i64::try_from(second.id).unwrap()),
        "the record keeps who approved"
    );
    assert_eq!(why.as_deref(), Some("Nur Titel, keine Daten"));
    let (status, _) = call(&app, &second, "references.class.approve", &approve(id)).await;
    assert_eq!(status, 404, "nothing waits any more");
}

#[laravel::test]
async fn a_waiting_lowering_is_withdrawn_or_replaced_by_a_class_set_directly(app: Application) {
    let org = org(&app).await;
    let (_, created) = requirement(&app, &org, &json!({})).await;
    let reference = created["ref"].as_str().unwrap().to_owned();
    let lower = json!({ "reference": reference, "class": "V1", "reason": "Öffentlich" });
    let only = json!({ "reference": reference });
    let waits = || async { !call(&app, &org.lead, "references.class.request", &only).await.1["waiting"].is_null() };
    assert_eq!(call(&app, &org.lead, "references.class.update", &lower).await.0, 200);
    assert!(waits().await);
    let (status, _) = call(&app, &org.member, "references.class.withdraw", &only).await;
    assert_eq!(status, 403, "only who may edit withdraws");
    let (status, body) = call(&app, &org.lead, "references.class.withdraw", &only).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["class"]["class"], "V2");
    assert!(!waits().await);
    assert_eq!(call(&app, &org.lead, "references.class.withdraw", &only).await.0, 404);
    // A new request after a withdrawal; a class set directly replaces it.
    assert_eq!(call(&app, &org.lead, "references.class.update", &lower).await.0, 200);
    let set = json!({ "reference": reference, "class": "V2" });
    let (status, body) = call(&app, &org.lead, "references.class.update", &set).await;
    assert_eq!(status, 200, "{body}");
    assert!(!waits().await);
    let statuses: Vec<(String,)> = laravel::db::query!("SELECT status FROM artifact_class_requests ORDER BY id")
        .select_as()
        .await
        .unwrap();
    assert_eq!(statuses, [("withdrawn".to_owned(),), ("superseded".to_owned(),)]);
    // A reason for a class that is not below the default is refused.
    let raise = json!({ "reference": reference, "class": "V2", "reason": "Warum nicht" });
    assert_eq!(call(&app, &org.lead, "references.class.update", &raise).await.0, 422);
}

#[laravel::test]
async fn a_ticket_requester_never_sees_a_lowering_of_their_ticket(app: Application) {
    let org = org(&app).await;
    let (_, asked) = ticket(&app, &org.member, &json!({})).await;
    let lower = json!({ "reference": asked["ref"], "class": "V1", "reason": "Interner Grund" });
    let (status, body) = call(&app, &org.lead, "references.class.update", &lower).await;
    assert_eq!(status, 200, "{body}");
    let (status, shown) = call(&app, &org.member, "tickets.show", &json!({ "ticket_id": asked["id"] })).await;
    assert_eq!(status, 200, "{shown}");
    assert!(!shown.to_string().contains("Interner Grund"), "{shown}");
    let (status, _) = call(
        &app,
        &org.member,
        "references.class.request",
        &json!({ "reference": asked["ref"] }),
    )
    .await;
    assert_eq!(status, 403);
    // Approving tells them nothing either: 403 whether a lowering waits or not.
    let approve = json!({ "reference": asked["ref"], "request_id": 1 });
    let (status, _) = call(&app, &org.member, "references.class.approve", &approve).await;
    assert_eq!(status, 403, "while one waits");
    let only = json!({ "reference": asked["ref"] });
    assert_eq!(call(&app, &org.lead, "references.class.withdraw", &only).await.0, 200);
    let (status, _) = call(&app, &org.member, "references.class.approve", &approve).await;
    assert_eq!(status, 403, "while none waits");
}
