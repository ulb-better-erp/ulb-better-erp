//! Demo set `penpot-link`: the requirement "Barrierefreie Trefferliste"
//! (demo set `requirements`) links its design in Penpot's cloud, with the
//! screenshot of its space as preview. Through the same function as the
//! command.

use super::{KEY, PenpotLink, store};
use crate::bundles::files::SpaceFile;
use crate::bundles::requirements::Requirement;
use crate::identity::demo::account;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["requirements"],
        description: "A Penpot design linked from the requirement \"Barrierefreie Trefferliste\", with its \
            screenshot as preview",
        seed: seed_links,
    }
}

const WRITER: &str = "ben.schulz@example.org";
const REQUIREMENT: &str = "Barrierefreie Trefferliste";
const PREVIEW: &str = "Trefferliste-Entwurf.png";
/// A made-up design of Penpot's cloud: the demo stores links, it never
/// calls Penpot.
const DESIGN: &str = "https://design.penpot.app/#/workspace?team-id=4b4c2f6e-6c1a-4f43-9c5e-1d2f3a4b5c6d\
    &file-id=7e1f8a52-3b9c-4d2e-8f6a-0c1b2d3e4f5a&page-id=9a8b7c6d-5e4f-4a3b-2c1d-0e9f8a7b6c5d";

fn seed_links(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let Some(requirement) = Requirement::first_where(Requirement::title.eq(REQUIREMENT)).await? else {
            return Err(laravel::abort_with(
                500,
                "demo requirement Barrierefreie Trefferliste is missing",
            ));
        };
        let linked = PenpotLink::query()
            .filter(PenpotLink::requirement_id.eq(requirement.id))
            .first()
            .await?;
        if linked.is_some() {
            return Ok(());
        }
        let preview = SpaceFile::query()
            .filter(SpaceFile::space_id.eq(requirement.space_id) & SpaceFile::name.eq(PREVIEW))
            .first()
            .await?
            .map(|file| file.id);
        let writer = account(WRITER).await?;
        store(writer.id, requirement.id, DESIGN, "Trefferliste, Entwurf 2", preview).await?;
        Ok(())
    })
}
