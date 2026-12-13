//! Demo set `wiki`: a few pages in the wikis of the two demo spaces whose
//! teams the demo set `gitlab-sync` links to GitLab groups, as if pulled
//! from there. No GitLab is called. One page documents a demo work item
//! and holds a file of the demo set `files` (#36), so the page and the
//! work item each show the other's file.

use super::{KEY, SYNCED, WikiPage, WikiPageFile, WikiPageLink, team_link};
use crate::bundles::files::SpaceFile;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::spaces::Space;

/// Page slug, the work item it documents, the file of its space it holds.
const LINKED: [(&str, &str, &str); 1] = [("Ablauf-Scanauftrag", "Viewer für Handschriften", "Scanplan.txt")];

/// Space, slug, title, text.
const PAGES: [(&str, &str, &str, &str); 4] = [
    (
        "Katalogdienste",
        "home",
        "home",
        "# Katalogdienste\n\nWillkommen im Wiki des Teams. Hier stehen Regeln, Abläufe und Ansprechstellen.\n",
    ),
    (
        "Katalogdienste",
        "Regeln/Normdaten",
        "Regeln/Normdaten",
        "# Normdaten\n\n1. Personen immer mit GND-Nummer erfassen.\n2. Dubletten im Wochenbericht melden.\n",
    ),
    (
        "Digitale Sammlungen",
        "home",
        "home",
        "# Digitale Sammlungen\n\nScanaufträge, Viewer und Metadaten der Sammlungen.\n",
    ),
    (
        "Digitale Sammlungen",
        "Ablauf-Scanauftrag",
        "Ablauf Scanauftrag",
        "# Ablauf Scanauftrag\n\n- Auftrag im Board anlegen\n- Kasten aus dem Magazin holen\n- Scannen, prüfen, \
         freigeben\n",
    ),
];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-spaces", "gitlab-sync", "files"],
        description: "Wiki pages in two demo spaces whose teams are linked to GitLab, as if pulled from there; \
            one linked with a work item and holding a file",
        seed: seed_pages,
    }
}

fn seed_pages(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (space, slug, title, content) in PAGES {
            let Some(space) = Space::first_where(Space::name.eq(space)).await? else {
                return Err(laravel::abort_with(500, format!("demo space `{space}` is missing")));
            };
            let Some(link) = team_link(&space).await? else {
                return Err(laravel::abort_with(
                    500,
                    format!("the team of demo space `{}` is not linked", space.name),
                ));
            };
            let present = WikiPage::query()
                .filter(WikiPage::space_id.eq(space.id) & WikiPage::slug.eq(slug))
                .count()
                .await?;
            if present == 0 {
                laravel::model::create!(WikiPage {
                    space_id: space.id,
                    group_id: link.group_id,
                    slug: Some(slug.to_owned()),
                    title: title,
                    content: content,
                    format: ulb_bundle_wiki::FORMAT,
                    version: 1_u64,
                    sync_state: SYNCED
                })
                .await?;
            }
        }
        for (slug, title, name) in LINKED {
            link_demo(slug, title, name).await?;
        }
        Ok(())
    })
}

async fn link_demo(slug: &str, title: &str, name: &str) -> laravel::Result<()> {
    let missing = |what: String| laravel::abort_with(500, format!("demo {what} is missing"));
    let page = WikiPage::first_where(WikiPage::slug.eq(slug))
        .await?
        .ok_or_else(|| missing(format!("page `{slug}`")))?;
    let item = WorkItem::first_where(WorkItem::title.eq(title))
        .await?
        .ok_or_else(|| missing(format!("work item `{title}`")))?;
    let file = SpaceFile::first_where(SpaceFile::space_id.eq(page.space_id) & SpaceFile::name.eq(name))
        .await?
        .ok_or_else(|| missing(format!("file `{name}`")))?;
    let linked = WikiPageLink::query()
        .filter(WikiPageLink::wiki_page_id.eq(page.id) & WikiPageLink::work_item_id.eq(item.id))
        .count()
        .await?;
    if linked == 0 {
        laravel::model::create!(WikiPageLink {
            wiki_page_id: page.id,
            work_item_id: item.id
        })
        .await?;
    }
    let held = WikiPageFile::query()
        .filter(WikiPageFile::space_file_id.eq(file.id))
        .count()
        .await?;
    if held == 0 {
        laravel::model::create!(WikiPageFile {
            wiki_page_id: page.id,
            space_file_id: file.id
        })
        .await?;
    }
    Ok(())
}
