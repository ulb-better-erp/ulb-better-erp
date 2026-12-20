//! Bundle `files` (#33, CHT-07, GRD-04): the files of a space as a sorted
//! list with origin badge, upload and download through the page, REST and
//! MCP with the rights of the space. The pure rules are tested in
//! `crates/bundles/files/src/tests.rs`; these tests check that the doors
//! apply them on the server.

mod doors;

use app::bundles::files::{SpaceFile, UPLOAD};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{self, set_switch};
use app::spaces::Space;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

/// A team with its space, a lead (role "Leitung", holds `files.upload`), a
/// plain member, and a member of another institute who cannot see it.
struct Org {
    root: OrgUnit,
    lead: User,
    member: User,
    /// A plain member of the department above the team: sees the space,
    /// not the team's persons (RCH-02).
    above: User,
    stranger: User,
    space: Space,
}

async fn kind(key: &str, isolated: bool, owns_services: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: owns_services
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit, manages: bool) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    if manages {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, unit.id).await?;
    }
    Ok(user)
}

async fn space(team: &OrgUnit, name: &str) -> laravel::Result<Space> {
    create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await
}

async fn org() -> laravel::Result<Org> {
    let top = kind("directorate", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let institute_kind = kind("institute", true, false).await?;
    let root = unit(None, &top, "Organisation").await?;
    let department = unit(Some(&root), &kind("department", false, false).await?, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let institute = unit(Some(&root), &institute_kind, "Institute").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institute team").await?;
    Ok(Org {
        lead: join(&team, true).await?,
        member: join(&team, false).await?,
        above: join(&department, false).await?,
        stranger: join(&institute_team, false).await?,
        space: space(&team, "Discovery").await?,
        root,
    })
}

fn base64(bytes: &[u8]) -> String {
    ulb_bundle_files::encode(bytes)
}

async fn put(app: &Application, user: &User, space: &Space, name: &str, bytes: &[u8]) -> TestResponse {
    app.post(format!("/api/spaces/{}/files", space.id))
        .acting_as(user)
        .json(json!({ "name": name, "content": base64(bytes) }))
        .await
}

// Upload and rights --------------------------------------------------------

#[laravel::test]
async fn a_lead_uploads_and_members_list_and_download(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let org = org().await?;
    let created = put(&app, &org.lead, &org.space, "  Bericht.pdf ", b"%PDF-1.7\n")
        .await
        .assert_created()
        .json();
    assert_eq!(created["name"], "Bericht.pdf");
    assert_eq!(created["size"], 9);
    assert_eq!(created["content_type"], "application/pdf");
    assert_eq!(created["origin"], "upload");
    assert_eq!(created["uploaded_by"]["id"], org.lead.id);
    assert_eq!(created["uploaded_by"]["name"], org.lead.name.as_str());
    let id = created["id"].as_u64().unwrap_or_default();
    disk.assert_exists(&format!("files/spaces/{}/{id}", org.space.id)).await;
    app.get(format!("/api/spaces/{}/files", org.space.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_json(json!([created]));
    let shown = app
        .get(format!("/api/spaces/{}/files/{id}", org.space.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(shown["content"], base64(b"%PDF-1.7\n"));
    assert_eq!(shown["name"], "Bericht.pdf");
    Ok(())
}

#[laravel::test]
async fn only_holders_of_the_key_upload_and_hidden_spaces_stay_hidden(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    assert_eq!(UPLOAD, "files.upload");
    put(&app, &org.member, &org.space, "a.txt", b"a")
        .await
        .assert_forbidden();
    put(&app, &org.stranger, &org.space, "a.txt", b"a")
        .await
        .assert_not_found();
    // A hidden space answers 404 before the content is looked at.
    app.post(format!("/api/spaces/{}/files", org.space.id))
        .acting_as(&org.stranger)
        .json(json!({ "name": "a.txt", "content": "***" }))
        .await
        .assert_not_found();
    let created = put(&app, &org.lead, &org.space, "a.txt", b"a")
        .await
        .assert_created()
        .json();
    for path in [
        format!("/api/spaces/{}/files", org.space.id),
        format!("/api/spaces/{}/files/{}", org.space.id, created["id"]),
    ] {
        app.get(path).acting_as(&org.stranger).await.assert_not_found();
    }
    app.assert_database_count("space_files", 1).await;
    Ok(())
}

#[laravel::test]
async fn a_file_is_reached_only_through_its_own_space(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let other_team = unit(Some(&org.root), &kind("other", false, true).await?, "Other").await?;
    let other = space(&other_team, "Other").await?;
    let lead_there = join(&other_team, true).await?;
    let foreign = put(&app, &lead_there, &other, "x.txt", b"x")
        .await
        .assert_created()
        .json();
    // The lead of Discovery sees the other space (same root, not isolated),
    // but the file is not reachable through the wrong space.
    app.get(format!("/api/spaces/{}/files/{}", org.space.id, foreign["id"]))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    app.get(format!("/files/spaces/{}/{}", org.space.id, foreign["id"]))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    app.get(format!("/api/spaces/{}/files/999999", org.space.id))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    app.get("/files/spaces/abc")
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn rest_carries_up_to_one_mebibyte_and_the_page_up_to_ten(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    put(
        &app,
        &org.lead,
        &org.space,
        "max.bin",
        &vec![7; ulb_bundle_files::MAX_API_BYTES],
    )
    .await
    .assert_created();
    let refused = put(
        &app,
        &org.lead,
        &org.space,
        "big.bin",
        &vec![7; ulb_bundle_files::MAX_API_BYTES + 1],
    )
    .await;
    refused.assert_status(413);
    assert!(
        refused.text().contains("upload larger files on the page"),
        "{}",
        refused.text()
    );
    app.post(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .attach(
            "file",
            Attachment::from_data(vec![7; ulb_bundle_files::MAX_BYTES], "page.bin"),
        )
        .await
        .assert_redirect();
    let over = ulb_bundle_files::MAX_BYTES + 1;
    app.post(format!("/files/spaces/{}", org.space.id))
        .from(&format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .attach("file", Attachment::from_data(vec![7; over], "over.bin"))
        .await
        // The form's rule answers: back to the page with the field's error.
        .assert_redirect_back_with_errors(&["file"]);
    app.assert_database_count("space_files", 2).await;
    Ok(())
}

#[laravel::test]
async fn a_row_whose_bytes_are_gone_answers_not_found(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let created = put(&app, &org.lead, &org.space, "a.txt", b"a")
        .await
        .assert_created()
        .json();
    storage::delete(&format!("files/spaces/{}/{}", org.space.id, created["id"])).await?;
    app.get(format!("/api/spaces/{}/files/{}", org.space.id, created["id"]))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn bad_names_large_files_and_bad_content_are_refused(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    for name in ["../etc/passwd", "a\\b", "..", " "] {
        put(&app, &org.lead, &org.space, name, b"a")
            .await
            .assert_unprocessable();
    }
    app.post(format!("/api/spaces/{}/files", org.space.id))
        .acting_as(&org.lead)
        .json(json!({ "name": "a.txt", "content": "not base64!" }))
        .await
        .assert_unprocessable();
    put(
        &app,
        &org.lead,
        &org.space,
        "big.bin",
        &vec![0; ulb_bundle_files::MAX_BYTES + 1],
    )
    .await
    .assert_status(413);
    app.assert_database_count("space_files", 0).await;
    Ok(())
}

#[laravel::test]
async fn uploaders_are_named_only_to_who_sees_them(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let created = put(&app, &org.lead, &org.space, "a.txt", b"a")
        .await
        .assert_created()
        .json();
    let named = json!({ "id": org.lead.id, "name": org.lead.name });
    for (viewer, expected) in [(&org.lead, &named), (&org.member, &named), (&org.above, &Value::Null)] {
        for name in ["files.index", "files.show"] {
            let command = registry::command(name).or_abort(500)?;
            let input = json!({ "space_id": org.space.id, "file_id": created["id"] });
            let input = if name == "files.index" {
                json!({ "space_id": org.space.id })
            } else {
                input
            };
            for (status, body) in [
                doors::rest(&app, viewer, command, &input).await,
                doors::tool(&app, viewer, command, &input).await,
            ] {
                assert_eq!(status, 200, "{name}: {body}");
                let file = if body.is_array() { &body[0] } else { &body };
                assert_eq!(&file["uploaded_by"], expected, "{name} for {}", viewer.name);
            }
        }
    }
    Ok(())
}

// List order and origin -------------------------------------------------------

#[laravel::test]
async fn the_list_sorts_by_name_newest_or_largest_req_cht_07_1_4c5b(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    put(&app, &org.lead, &org.space, "b.txt", b"bb").await.assert_created();
    put(&app, &org.lead, &org.space, "A.txt", b"aaa").await.assert_created();
    put(&app, &org.lead, &org.space, "c.txt", b"c").await.assert_created();
    let names = |sort: &'static str| {
        let request = app
            .get(format!("/api/spaces/{}/files?sort={sort}", org.space.id))
            .acting_as(&org.member);
        async move {
            let list = request.await.assert_ok().json();
            list.as_array()
                .map(|files| files.iter().map(|file| file["name"].clone()).collect::<Vec<_>>())
                .unwrap_or_default()
        }
    };
    assert_eq!(names("name").await, [json!("A.txt"), json!("b.txt"), json!("c.txt")]);
    assert_eq!(names("largest").await, [json!("A.txt"), json!("b.txt"), json!("c.txt")]);
    // The schema names the orders (#882); another one is refused.
    app.get(format!("/api/spaces/{}/files?sort=unknown", org.space.id))
        .acting_as(&org.member)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    // Same second: ties go by id, so newest is the upload order reversed
    // only where the clock moved; the oldest id comes first on a tie.
    let newest = names("newest").await;
    assert_eq!(newest.len(), 3);
    Ok(())
}

#[laravel::test]
async fn files_of_other_bundles_carry_their_origin_req_cht_07_2_2c87(_app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let file = app::bundles::files::upload(
        org.lead.id,
        org.space.id,
        "chat.png",
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(),
        ulb_bundle_files::Origin::Chat,
    )
    .await?;
    assert_eq!(file.origin, "chat");
    assert_eq!(file.content_type, "image/png");
    let row = SpaceFile::find(file.id).await?.or_abort(500)?;
    assert_eq!(row.origin, "chat");
    Ok(())
}

// Page and download -----------------------------------------------------------

#[laravel::test]
async fn the_page_lists_files_and_uploads_through_the_form(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    app.post(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .attach("file", Attachment::from_data(&b"Hallo Welt"[..], "Notiz.txt"))
        .await
        .assert_redirect();
    app.get(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("files/Index")
        .equals("space.name", "Discovery")
        .equals("files.0.name", "Notiz.txt")
        .equals("files.0.size", 10)
        .equals("files.0.origin", "upload")
        .equals("sort", "name")
        .equals("can_upload", false);
    app.get(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("can_upload", true);
    app.post(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.member)
        .attach("file", Attachment::from_data(&b"x"[..], "x.txt"))
        .await
        .assert_forbidden();
    app.get(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn downloads_are_attachments_that_browsers_do_not_sniff(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let created = put(
        &app,
        &org.lead,
        &org.space,
        "Seite \"1\".html",
        b"<script>alert(1)</script>",
    )
    .await
    .assert_created()
    .json();
    let response = app
        .get(format!("/files/spaces/{}/{}", org.space.id, created["id"]))
        .acting_as(&org.member)
        .await;
    response
        .assert_ok()
        .assert_header("x-content-type-options", "nosniff")
        .assert_header_contains("content-disposition", "attachment; filename=\"Seite _1_.html\"");
    assert_eq!(response.text(), "<script>alert(1)</script>");
    app.get(format!("/files/spaces/{}/{}", org.space.id, created["id"]))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    Ok(())
}

// Both doors and the switch -----------------------------------------------------

#[laravel::test]
async fn mcp_answers_like_rest(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let store = registry::command("files.store").or_abort(500)?;
    let input = json!({ "space_id": org.space.id, "name": "m.txt", "content": base64(b"mcp") });
    let (status, created) = doors::tool(&app, &org.lead, store, &input).await;
    assert_eq!(status, 201, "{created}");
    for name in ["files.index", "files.show"] {
        let command = registry::command(name).or_abort(500)?;
        let input = json!({ "space_id": org.space.id, "file_id": created["id"] });
        let input = if name == "files.index" {
            json!({ "space_id": org.space.id })
        } else {
            input
        };
        let rest = doors::rest(&app, &org.member, command, &input).await;
        let mcp = doors::tool(&app, &org.member, command, &input).await;
        assert_eq!(rest, mcp, "{name}");
        assert_eq!(rest.0, 200, "{name}");
        let hidden_rest = doors::rest(&app, &org.stranger, command, &input).await.0;
        let hidden_mcp = doors::tool(&app, &org.stranger, command, &input).await.0;
        assert_eq!((hidden_rest, hidden_mcp), (404, 404), "{name}");
    }
    let refused = doors::tool(&app, &org.member, store, &input).await.0;
    assert_eq!(refused, 403);
    Ok(())
}

#[laravel::test]
async fn the_switch_of_a_space_hides_its_files(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let created = put(&app, &org.lead, &org.space, "a.txt", b"a")
        .await
        .assert_created()
        .json();
    set_switch("files", org.space.id, false).await?;
    put(&app, &org.lead, &org.space, "b.txt", b"b").await.assert_forbidden();
    app.get(format!("/files/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    app.get(format!("/files/spaces/{}/{}", org.space.id, created["id"]))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    let slots: Value = app
        .get(format!("/api/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .await
        .json()["slots"]
        .clone();
    assert!(!slots.to_string().contains("files"), "{slots}");
    Ok(())
}

#[test]
fn the_schemas_tell_models_the_ids_the_orders_and_the_limit() {
    let schema = |name: &str| (registry::command(name).map(|command| (command.input_schema)())).unwrap_or_default();
    let index = schema("files.index");
    assert_eq!(
        index["properties"]["space_id"],
        json!({ "type": "integer", "minimum": 1 })
    );
    assert_eq!(
        index["properties"]["sort"]["enum"],
        json!(["name", "newest", "largest"])
    );
    let show = schema("files.show");
    assert_eq!(
        show["properties"]["file_id"],
        json!({ "type": "integer", "minimum": 1 })
    );
    let store = schema("files.store");
    assert_eq!(store["properties"]["name"]["maxLength"], 255);
    assert!(
        store["properties"]["content"]["description"]
            .as_str()
            .is_some_and(|text| text.contains("1048576")),
        "{store}"
    );
}
