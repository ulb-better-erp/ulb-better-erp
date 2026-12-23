//! Bundle `wiki`, slice #36 (CHT-06): wiki pages linked with work items
//! both ways, files only in the files store, shown one level deep, on REST
//! and MCP alike. What a user sees is in e2e/tests/wiki-links.spec.ts.

mod doors;

use app::bundles::files::SpaceFile;
use app::bundles::gitlab_sync::models::{GitLabGroupLink, WorkItem};
use app::bundles::wiki::{WikiPage, WikiPageFile, WikiPageLink};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{Command, Method, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// The team Web with its space, two pages and two work items; a lead
/// (role "Leitung": `wiki.edit`, `files.upload`), a plain member, the team
/// Daten with its space, page and work item, and a member of an isolated
/// institute with a work item nobody else sees.
struct Org {
    space: Space,
    page: WikiPage,
    second: WikiPage,
    item: WorkItem,
    other_item: WorkItem,
    data_space: Space,
    data_page: WikiPage,
    data_item: WorkItem,
    hidden_item: WorkItem,
    lead: User,
    member: User,
    stranger: User,
}

async fn kind(key: &str, isolated: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: true
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|parent| parent.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit, lead: bool) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    if lead {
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

static ISSUES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(7000);

async fn item(team: &OrgUnit, title: &str) -> laravel::Result<WorkItem> {
    let issue = ISSUES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    create!(WorkItem {
        org_unit_id: team.id,
        gitlab_project_id: 101,
        gitlab_issue_id: Some(issue),
        gitlab_iid: Some(issue),
        title: title,
        state: "opened",
        web_url: None,
        gitlab_updated_at: None,
        sync_state: "synced"
    })
    .await
}

/// A page as the pull leaves it, in the GitLab group of the space's team
/// (group id = team id here).
async fn page(space: &Space, title: &str) -> laravel::Result<WikiPage> {
    create!(WikiPage {
        space_id: space.id,
        group_id: space.team_id,
        slug: Some(title.to_owned()),
        title: title,
        content: "",
        format: "markdown",
        version: 1_u64,
        sync_state: "synced"
    })
    .await
}

async fn org() -> laravel::Result<Org> {
    let plain = kind("department", false).await?;
    let root = unit(None, &plain, "Organisation").await?;
    let web = unit(Some(&root), &plain, "Web").await?;
    let data = unit(Some(&root), &plain, "Daten").await?;
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institut").await?;
    for (team, path) in [(&web, "ulb/web"), (&data, "ulb/daten")] {
        create!(GitLabGroupLink {
            org_unit_id: team.id,
            group_id: team.id,
            group_path: path,
            level: "team"
        })
        .await?;
    }
    let space = space(&web, "Web").await?;
    let data_space = self::space(&data, "Daten").await?;
    let lead = join(&web, true).await?;
    // The lead of Web also leads Daten: a link across teams is refused by
    // the rule, not by the rights.
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, data.id).await?;
    Ok(Org {
        page: page(&space, "Ablauf").await?,
        second: page(&space, "Betrieb").await?,
        item: item(&web, "Suchindex").await?,
        other_item: item(&web, "Katalogexport").await?,
        data_page: page(&data_space, "Daten-Ablauf").await?,
        data_item: item(&data, "Datenimport").await?,
        hidden_item: item(&institute, "Geheim").await?,
        member: join(&web, false).await?,
        stranger: join(&institute, false).await?,
        lead,
        space,
        data_space,
    })
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// Calls `name` on both doors; asserts the same status, and the same
/// answer for a read.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 < 300 && command(name).method == Method::Get {
        assert_eq!(rest.1, mcp.1, "{name}");
    }
    rest
}

fn link_input(page: &WikiPage, item: &WorkItem) -> Value {
    json!({ "space_id": page.space_id, "page_id": page.id, "work_item_id": item.id })
}

fn page_input(page: &WikiPage) -> Value {
    json!({ "space_id": page.space_id, "page_id": page.id })
}

fn item_input(item: &WorkItem) -> Value {
    json!({ "item_id": item.id })
}

fn page_file(page: &WikiPage, name: &str) -> Value {
    json!({ "space_id": page.space_id, "page_id": page.id, "name": name, "content": ulb_bundle_files::encode(b"Hallo") })
}

fn item_file(item: &WorkItem, name: &str) -> Value {
    json!({ "item_id": item.id, "name": name, "content": ulb_bundle_files::encode(b"Hallo") })
}

/// The names of `files`.
fn names(files: &Value) -> Vec<String> {
    files
        .as_array()
        .unwrap_or_else(|| panic!("no file list: {files}"))
        .iter()
        .filter_map(|file| file["name"].as_str().map(str::to_owned))
        .collect()
}

/// The numbers of the work items of a page's links.
fn numbers(links: &Value) -> Vec<u64> {
    links["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {links}"))
        .iter()
        .filter_map(|item| item["number"].as_u64())
        .collect()
}

/// The titles of the pages of a work item.
fn titles(pages: &Value) -> Vec<String> {
    pages["pages"]
        .as_array()
        .unwrap_or_else(|| panic!("no pages: {pages}"))
        .iter()
        .filter_map(|page| page["title"].as_str().map(str::to_owned))
        .collect()
}

// Criterion 1: a two-way link between a work item and a wiki page. ---------

#[laravel::test]
async fn a_link_shows_on_the_page_and_on_the_work_item_on_both_doors_req_cht_06_1_817c(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let (status, linked) = both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    // REST linked, MCP linked the same pair again: no error, one link.
    assert_eq!(status, 201, "{linked}");
    assert_eq!(numbers(&linked), [org.item.id]);
    assert_eq!(WikiPageLink::query().count().await?, 1);
    assert_eq!(linked["items"][0]["id"], format!("WI-{}", org.item.id));
    assert_eq!(linked["items"][0]["url"], format!("/work-items/{}", org.item.id));
    assert_eq!(linked["items"][0]["title"], "Suchindex");
    assert_eq!(linked["work_items"], true);

    let (status, read) = both(&app, &org.member, "wiki.links.index", &page_input(&org.page)).await;
    assert_eq!(status, 200);
    assert_eq!(numbers(&read), [org.item.id]);
    let (_, unlinked) = both(&app, &org.member, "wiki.links.index", &page_input(&org.second)).await;
    assert_eq!(numbers(&unlinked), Vec::<u64>::new());

    let (status, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(status, 200, "{pages}");
    assert_eq!(titles(&pages), ["Ablauf"]);
    assert_eq!(
        pages["pages"][0]["url"],
        format!("/wiki/spaces/{}?page={}", org.space.id, org.page.id)
    );
    let (_, none) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.other_item)).await;
    assert_eq!(titles(&none), Vec::<String>::new());

    // Both pages of the space link the work item: it lists them by title.
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.second, &org.item)).await;
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(titles(&pages), ["Ablauf", "Betrieb"]);

    // Unlinking removes the link on both sides, twice is no error.
    let (status, after) = both(&app, &org.lead, "wiki.links.destroy", &link_input(&org.page, &org.item)).await;
    assert_eq!(status, 200, "{after}");
    assert_eq!(numbers(&after), Vec::<u64>::new());
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(titles(&pages), ["Betrieb"]);
    Ok(())
}

#[laravel::test]
async fn only_editors_link_and_only_within_the_team_of_the_space(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let (status, body) = both(&app, &org.member, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    assert_eq!(status, 403, "{body}");
    let (status, _) = both(
        &app,
        &org.stranger,
        "wiki.links.store",
        &link_input(&org.page, &org.item),
    )
    .await;
    assert_eq!(status, 404);
    // A work item of another team, even one the lead sees and edits.
    let (status, body) = both(
        &app,
        &org.lead,
        "wiki.links.store",
        &link_input(&org.page, &org.data_item),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["message"], "Das Arbeitspaket gehört nicht zum Team dieses Raums.");
    // A work item the caller does not see is not found, whatever its team.
    let (status, _) = both(
        &app,
        &org.lead,
        "wiki.links.store",
        &link_input(&org.page, &org.hidden_item),
    )
    .await;
    assert_eq!(status, 404);
    let missing = json!({ "space_id": org.space.id, "page_id": org.page.id, "work_item_id": 99_999_999 });
    let (status, _) = both(&app, &org.lead, "wiki.links.store", &missing).await;
    assert_eq!(status, 404);
    assert_eq!(WikiPageLink::query().count().await?, 0);

    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    let (status, _) = both(
        &app,
        &org.member,
        "wiki.links.destroy",
        &link_input(&org.page, &org.item),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = both(&app, &org.stranger, "wiki.links.index", &page_input(&org.page)).await;
    assert_eq!(status, 404);
    let (status, _) = both(&app, &org.stranger, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(status, 404);
    assert_eq!(WikiPageLink::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn a_page_links_at_most_fifty_work_items_and_a_work_item_at_most_fifty_pages(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let web = OrgUnit::find(org.space.team_id).await?.expect("team");
    let mut items = Vec::new();
    for n in 0..50 {
        items.push(item(&web, &format!("Paket {n}")).await?);
    }
    // 49 links stored, the 50th through the doors (the rate limit allows
    // no 50 calls in a row).
    for item in &items[1..] {
        create!(WikiPageLink {
            wiki_page_id: org.page.id,
            work_item_id: item.id
        })
        .await?;
    }
    let (status, body) = both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &items[0])).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(numbers(&body).len(), 50);
    // Linking a linked one again is still fine at the limit.
    let (status, _) = both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &items[1])).await;
    assert_eq!(status, 201);
    let (status, body) = both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    assert_eq!(status, 409, "{body}");

    // The work item Paket 0 is linked with Ablauf; 48 more pages, then one.
    for n in 0..48 {
        let page = page(&org.space, &format!("Seite {n}")).await?;
        create!(WikiPageLink {
            wiki_page_id: page.id,
            work_item_id: items[0].id
        })
        .await?;
    }
    let last = page(&org.space, "Seite 48").await?;
    let (status, _) = both(&app, &org.lead, "wiki.links.store", &link_input(&last, &items[0])).await;
    assert_eq!(status, 201);
    let (status, body) = both(&app, &org.lead, "wiki.links.store", &link_input(&org.second, &items[0])).await;
    assert_eq!(status, 409, "{body}");
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&items[0])).await;
    assert_eq!(titles(&pages).len(), 50);
    assert_eq!(WikiPageLink::query().count().await?, 99);
    Ok(())
}

// Criterion 2: files attached to a linked page appear on the work item and
// vice versa, one level deep. ----------------------------------------------

#[laravel::test]
async fn files_of_each_side_show_on_the_other_one_level_deep_req_cht_06_2_96ad(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let (status, file) = both(&app, &org.lead, "wiki.files.store", &page_file(&org.page, "ablauf.txt")).await;
    assert_eq!(status, 201, "{file}");
    assert!(file.get("uploaded_by").is_none(), "no person: {file}");
    let stored = SpaceFile::find(file["id"].as_u64().expect("id")).await?.expect("row");
    assert_eq!((stored.origin.as_str(), stored.space_id), ("wiki", org.space.id));
    both(
        &app,
        &org.lead,
        "wiki.files.store",
        &page_file(&org.second, "betrieb.txt"),
    )
    .await;
    both(
        &app,
        &org.lead,
        "work_items.files.store",
        &item_file(&org.item, "index.txt"),
    )
    .await;
    both(
        &app,
        &org.lead,
        "work_items.files.store",
        &item_file(&org.other_item, "export.txt"),
    )
    .await;
    // Both pages document the work item Suchindex; Ablauf also Katalogexport.
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.second, &org.item)).await;
    both(
        &app,
        &org.lead,
        "wiki.links.store",
        &link_input(&org.page, &org.other_item),
    )
    .await;

    // The page: its own files, and the own files of its work items.
    let (_, links) = both(&app, &org.member, "wiki.links.index", &page_input(&org.page)).await;
    assert_eq!(names(&links["files"]), ["ablauf.txt", "ablauf.txt"]);
    assert_eq!(numbers(&links), [org.item.id, org.other_item.id]);
    assert_eq!(names(&links["items"][0]["files"]), ["index.txt", "index.txt"]);
    assert_eq!(names(&links["items"][1]["files"]), ["export.txt", "export.txt"]);
    // Not the files of the other page linked with the same work item.
    assert!(!links.to_string().contains("betrieb.txt"), "{links}");

    // The work item: its own files stay its own; the pages bring theirs.
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(titles(&pages), ["Ablauf", "Betrieb"]);
    assert_eq!(names(&pages["pages"][0]["files"]), ["ablauf.txt", "ablauf.txt"]);
    assert_eq!(names(&pages["pages"][1]["files"]), ["betrieb.txt", "betrieb.txt"]);
    // Not the files of the other work item linked with the same page.
    assert!(!pages.to_string().contains("export.txt"), "{pages}");
    let (_, own) = both(&app, &org.member, "work_items.files.index", &item_input(&org.item)).await;
    assert_eq!(names(&own["files"]), ["index.txt", "index.txt"]);

    // The files live only in the files store: one row per upload, each in
    // the space, and a removed link leaves every file where it was.
    assert_eq!(
        SpaceFile::query()
            .filter(SpaceFile::space_id.eq(org.space.id))
            .count()
            .await?,
        8
    );
    assert_eq!(WikiPageFile::query().count().await?, 4);
    both(&app, &org.lead, "wiki.links.destroy", &link_input(&org.page, &org.item)).await;
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(titles(&pages), ["Betrieb"]);
    assert_eq!(SpaceFile::query().count().await?, 8);
    Ok(())
}

#[laravel::test]
async fn attaching_to_a_page_needs_the_upload_right_before_the_content_is_read(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let (status, body) = both(&app, &org.member, "wiki.files.store", &page_file(&org.page, "a.txt")).await;
    assert_eq!(status, 403, "{body}");
    let (status, _) = both(&app, &org.stranger, "wiki.files.store", &page_file(&org.page, "a.txt")).await;
    assert_eq!(status, 404);
    let bad = json!({ "space_id": org.space.id, "page_id": org.page.id, "name": "a.txt", "content": "not base64!" });
    let (status, _) = both(&app, &org.member, "wiki.files.store", &bad).await;
    assert_eq!(status, 403);
    let (status, _) = both(&app, &org.lead, "wiki.files.store", &bad).await;
    assert_eq!(status, 422);
    let large = json!({
        "space_id": org.space.id, "page_id": org.page.id, "name": "a.bin",
        "content": ulb_bundle_files::encode(&vec![0_u8; ulb_bundle_files::MAX_API_BYTES + 1]),
    });
    let (status, _) = both(&app, &org.lead, "wiki.files.store", &large).await;
    assert_eq!(status, 413);
    let (status, _) = both(&app, &org.lead, "wiki.files.store", &page_file(&org.page, "")).await;
    assert_eq!(status, 422);
    assert_eq!(WikiPageFile::query().count().await?, 0);
    assert_eq!(SpaceFile::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn a_page_removed_in_gitlab_takes_its_links_but_not_its_files(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    both(&app, &org.lead, "wiki.files.store", &page_file(&org.page, "ablauf.txt")).await;
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    let id = org.page.id.cast_signed();
    laravel::db::query!("DELETE FROM wiki_pages WHERE id = {id}")
        .update()
        .await?;
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(titles(&pages), Vec::<String>::new());
    assert_eq!(WikiPageLink::query().count().await?, 0);
    assert_eq!(WikiPageFile::query().count().await?, 0);
    // The file stays in the space's file store.
    assert_eq!(SpaceFile::query().count().await?, 2);
    Ok(())
}

// Switches ------------------------------------------------------------------

#[laravel::test]
async fn work_items_off_in_the_space_leave_the_page_without_links(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    set_switch("work-items", org.space.id, false).await?;
    let (status, body) = both(
        &app,
        &org.lead,
        "wiki.links.store",
        &link_input(&org.page, &org.other_item),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    let (_, links) = both(&app, &org.member, "wiki.links.index", &page_input(&org.page)).await;
    assert_eq!(links["work_items"], false);
    assert_eq!(numbers(&links), Vec::<u64>::new());
    Ok(())
}

#[laravel::test]
async fn files_off_in_the_space_leave_both_sides_without_files(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    both(&app, &org.lead, "wiki.files.store", &page_file(&org.page, "ablauf.txt")).await;
    both(
        &app,
        &org.lead,
        "work_items.files.store",
        &item_file(&org.item, "index.txt"),
    )
    .await;
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    set_switch("files", org.space.id, false).await?;
    let (status, body) = both(&app, &org.lead, "wiki.files.store", &page_file(&org.page, "neu.txt")).await;
    assert_eq!(status, 409, "{body}");
    let (_, links) = both(&app, &org.member, "wiki.links.index", &page_input(&org.page)).await;
    assert_eq!(links["files"], Value::Null);
    assert_eq!(links["items"][0]["files"], json!([]));
    let (_, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(pages["pages"][0]["files"], json!([]));
    Ok(())
}

#[laravel::test]
async fn the_wiki_off_in_the_space_hides_the_pages_of_a_work_item(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("wiki.0.title", "Ablauf")
        .equals("wiki.0.files", json!([]));
    set_switch("wiki", org.space.id, false).await?;
    let (status, _) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert!(status == 403 || status == 404, "{status}");
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("wiki", Value::Null);
    Ok(())
}

// The pages -----------------------------------------------------------------

#[laravel::test]
async fn the_wiki_page_shows_links_files_and_what_could_be_linked(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    both(&app, &org.lead, "wiki.links.store", &link_input(&org.page, &org.item)).await;
    app.get(format!("/wiki/spaces/{}?page={}", org.space.id, org.page.id))
        .acting_as(&org.lead)
        .await
        .assert_ok()
        .assert_inertia()
        .component("wiki/Index")
        .equals("links.items.0.number", org.item.id)
        .equals("links.files", json!([]))
        .equals(
            "candidates",
            json!([{ "number": org.other_item.id, "title": "Katalogexport" }]),
        )
        .equals("may_attach", true);
    // A member reads the links but links nothing and attaches nothing.
    app.get(format!("/wiki/spaces/{}?page={}", org.space.id, org.page.id))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("links.items.0.number", org.item.id)
        .equals("candidates", json!([]))
        .equals("may_attach", false);
    // Files switched off for the space: no files, and nothing to attach,
    // also for who may upload.
    set_switch("files", org.space.id, false).await?;
    app.get(format!("/wiki/spaces/{}?page={}", org.space.id, org.page.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("links.files", json!(null))
        .equals("may_attach", false);
    set_switch("files", org.space.id, true).await?;
    // A wiki without pages has nothing beside a page.
    app.get(format!("/wiki/spaces/{}", org.data_space.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("current.id", org.data_page.id)
        .equals(
            "candidates",
            json!([{ "number": org.data_item.id, "title": "Datenimport" }]),
        );
    Ok(())
}

// Generic: every wiki command that names a page reaches it only through its
// own space, on both doors (the class of bug "id of another space"). ------

#[laravel::test]
async fn every_page_command_refuses_a_page_of_another_space(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let page_commands: Vec<&Command> = app::registry::commands()
        .into_iter()
        .filter(|command| command.bundle == "wiki" && command.path.contains("{page_id}"))
        .collect();
    assert!(page_commands.len() >= 5, "wiki.show, wiki.update and the #36 commands");
    for command in page_commands {
        let all = json!({
            // The page of Daten, named through the space of Web.
            "space_id": org.space.id, "page_id": org.data_page.id, "work_item_id": org.item.id,
            "title": "Neu", "content": ulb_bundle_files::encode(b"x"), "version": 1, "name": "a.txt",
        });
        let schema = (command.input_schema)();
        let input: serde_json::Map<String, Value> = schema["properties"]
            .as_object()
            .expect("properties")
            .keys()
            .filter_map(|key| all.get(key).map(|value| (key.clone(), value.clone())))
            .collect();
        let input = Value::Object(input);
        let rest = doors::rest(&app, &org.lead, command, &input).await;
        let mcp = doors::tool(&app, &org.lead, command, &input).await;
        assert_eq!((rest.0, mcp.0), (404, 404), "{}: {} {}", command.name, rest.1, mcp.1);
    }
    assert_eq!(WikiPageLink::query().count().await?, 0);
    assert_eq!(WikiPageFile::query().count().await?, 0);
    Ok(())
}

/// A work item's wiki pages carry each page's class (CLS-02.14): stored, or
/// V2 without a row.
#[laravel::test]
async fn a_work_items_wiki_pages_carry_their_class(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for page in [&org.page, &org.second] {
        both(&app, &org.lead, "wiki.links.store", &link_input(page, &org.item)).await;
    }
    let (page, space) = (org.second.id, org.space.id);
    laravel::db::query!(
        "INSERT INTO artifact_classes (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
         VALUES ('WIKI', {page}, {space}, 'V1', 'V1', now(), now())"
    )
    .statement()
    .await?;
    let (status, pages) = both(&app, &org.member, "wiki.item_pages", &item_input(&org.item)).await;
    assert_eq!(status, 200, "{pages}");
    assert_eq!(titles(&pages), ["Ablauf", "Betrieb"]);
    assert_eq!(pages["pages"][0]["class"], "V2");
    assert_eq!(pages["pages"][1]["class"], "V1");
    Ok(())
}

// --- A file is hidden with the artifact that holds it (#995) ------------

/// What the space's files show `user`: the names in the list, and for
/// `file` the status of `files.show` and of the download page.
async fn files_seen(app: &Application, user: &User, space: &Space, file: u64) -> (Vec<String>, u16, u16) {
    let (status, list) = both(app, user, "files.index", &json!({ "space_id": space.id })).await;
    assert_eq!(status, 200, "{list}");
    let (shown, _) = both(
        app,
        user,
        "files.show",
        &json!({ "space_id": space.id, "file_id": file }),
    )
    .await;
    let page = app
        .get(format!("/files/spaces/{}/{file}", space.id))
        .acting_as(user)
        .await
        .status();
    (names(&list), shown, page.as_u16())
}

#[laravel::test]
async fn a_file_is_hidden_in_the_spaces_files_with_the_artifact_that_holds_it(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let id = |file: &Value| file["id"].as_u64().expect("id");
    let (_, of_page) = both(&app, &org.lead, "wiki.files.store", &page_file(&org.page, "ablauf.txt")).await;
    let (_, of_item) = both(
        &app,
        &org.lead,
        "work_items.files.store",
        &item_file(&org.item, "gutachten.txt"),
    )
    .await;
    let plain = json!({ "space_id": org.space.id, "name": "frei.txt", "content": ulb_bundle_files::encode(b"Hallo") });
    let (status, plain) = both(&app, &org.lead, "files.store", &plain).await;
    assert_eq!(status, 201, "{plain}");
    let (all, shown, page) = files_seen(&app, &org.member, &org.space, id(&of_item)).await;
    assert_eq!((shown, page), (200, 200));
    for name in ["ablauf.txt", "gutachten.txt", "frei.txt"] {
        assert!(all.iter().any(|listed| listed == name), "{name} in {all:?}");
    }
    let unknown = files_seen(&app, &org.member, &org.space, 999_999_999).await;

    // The work item is flagged as possibly V4: its file goes with it.
    let flag = json!({ "reference": format!("WI-{}", org.item.id) });
    app.post("/api/v4-flags")
        .acting_as(&org.member)
        .json(&flag)
        .await
        .assert_status(201);
    for reader in [&org.member, &org.lead] {
        let (listed, shown, page) = files_seen(&app, reader, &org.space, id(&of_item)).await;
        assert!(!listed.iter().any(|name| name == "gutachten.txt"), "{listed:?}");
        assert_eq!((shown, page), (unknown.1, unknown.2), "like a file that does not exist");
        assert!(listed.iter().any(|name| name == "ablauf.txt") && listed.iter().any(|name| name == "frei.txt"));
        let (_, shown, page) = files_seen(&app, reader, &org.space, id(&of_page)).await;
        assert_eq!((shown, page), (200, 200), "the page's file stays");
    }

    // Hidden and unknown answer alike, word for word.
    let hidden = both(
        &app,
        &org.member,
        "files.show",
        &json!({ "space_id": org.space.id, "file_id": id(&of_item) }),
    )
    .await;
    let missing = both(
        &app,
        &org.member,
        "files.show",
        &json!({ "space_id": org.space.id, "file_id": 999_999_999 }),
    )
    .await;
    assert_eq!(hidden, missing);
    // A wiki page takes no flag and is classed at most like its space, so
    // today it is hidden only with the space; its declaration still names
    // the page of each file, as the work items' names the item.
    for (origin, file, number) in [
        ("wiki", id(&of_page), org.page.id),
        ("work-item", id(&of_item), org.item.id),
    ] {
        let holders = app::bundles::files::holders();
        let holder = holders
            .iter()
            .find(|holder| holder.origin == origin)
            .unwrap_or_else(|| panic!("no holder for {origin}"));
        let asked = [file, id(&plain)];
        assert_eq!((holder.held)(&asked).await?, [(file, number)], "{origin}");
    }
    let (_, shown, page) = files_seen(&app, &org.lead, &org.space, id(&plain)).await;
    assert_eq!((shown, page), (200, 200));
    Ok(())
}

/// Every origin a bundle uploads with, other than a plain upload, has a
/// declared holder: a new kind of attachment cannot forget the rule.
#[test]
fn every_origin_a_bundle_uploads_with_declares_its_holder() {
    fn walk(dir: &std::path::Path, text: &mut String) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, text);
            } else if path.extension().is_some_and(|ext| ext == "rs") && !path.ends_with("files/demo.rs") {
                // The files' own demo set shows every badge without a holder.
                text.push_str(&std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut source = String::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut source,
    );
    let declared: Vec<&str> = app::bundles::files::holders()
        .iter()
        .map(|holder| holder.origin)
        .collect();
    let mut used = 0;
    for origin in ulb_bundle_files::Origin::ALL {
        if origin == ulb_bundle_files::Origin::Upload {
            continue;
        }
        let variant = format!("Origin::{origin:?}");
        if source.contains(&format!("{variant})")) || source.contains(&format!("{variant},")) {
            used += 1;
            assert!(
                declared.contains(&origin.key()),
                "{variant} is uploaded with but declares no FileHolder"
            );
        }
    }
    assert!(used >= 2, "the scan finds the work item and the wiki uploads");
    for origin in &declared {
        assert!(
            ulb_bundle_files::Origin::ALL.iter().any(|known| known.key() == *origin),
            "{origin}"
        );
    }
}
