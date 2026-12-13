//! Demo set `files`: a few files in two demo spaces, uploaded through the
//! same path as the web client (rules, store, rights of the uploader).

use ulb_bundle_files::Origin;

use super::{KEY, SpaceFile, upload};
use crate::identity::demo::account;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Space, uploader, file name, content, origin.
const FILES: [(&str, &str, &str, &str, Origin); 4] = [
    (
        "Katalogdienste",
        "ben.schulz@example.org",
        "Katalogisierungsregeln.md",
        "# Katalogisierungsregeln\n\n1. Titel nach Vorlage erfassen.\n2. Signatur prüfen.\n",
        Origin::Upload,
    ),
    (
        "Katalogdienste",
        "ben.schulz@example.org",
        "Dubletten-Dezember.csv",
        "titel;anzahl\nBibliotheken im Wandel;2\nEinführung in die Bibliothekswissenschaft;3\n",
        Origin::Chat,
    ),
    (
        "Digitale Sammlungen",
        "david.krueger@example.org",
        "Scanplan.txt",
        "Handschriften Kasten 1 bis 4, je 300 dpi, Farbkeil auf jeder Seite.\n",
        Origin::Upload,
    ),
    (
        "Digitale Sammlungen",
        "david.krueger@example.org",
        "Metadaten-Vorlage.json",
        "{\"titel\": \"\", \"datierung\": \"\", \"signatur\": \"\"}\n",
        Origin::WorkItem,
    ),
];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org", "core-spaces"],
        description: "Files in two demo spaces, uploaded by their team leads",
        seed: seed_files,
    }
}

fn seed_files(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (space, email, name, content, origin) in FILES {
            let space = crate::spaces::demo_space(space).await?;
            let present = SpaceFile::query()
                .filter(SpaceFile::space_id.eq(space.id) & SpaceFile::name.eq(name))
                .count()
                .await?;
            if present == 0 {
                let uploader = account(email).await?;
                upload(uploader.id, space.id, name, content.as_bytes().to_vec(), origin).await?;
            }
        }
        Ok(())
    })
}
