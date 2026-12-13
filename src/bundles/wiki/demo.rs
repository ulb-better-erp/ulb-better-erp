//! Demo set `wiki`: a few pages in the wikis of the two demo spaces whose
//! teams the demo set `gitlab-sync` links to GitLab groups, as if pulled
//! from there. No GitLab is called.

use super::{KEY, SYNCED, WikiPage, team_link};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::spaces::Space;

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
        depends_on: &["core-spaces", "gitlab-sync"],
        description: "Wiki pages in two demo spaces whose teams are linked to GitLab, as if pulled from there",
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
        Ok(())
    })
}
