//! Demo set `software-catalog`: two domains of an invented library with
//! their systems, components, APIs and resources
//! (`ulb_bundle_software_catalog::DEMO`), stored through the same function
//! as every other source. A second source shows an orphan (#337): a
//! retired component whose file is gone from its repository. Loaded only
//! by `demo:seed`.

use ulb_bundle_software_catalog::{DEMO, Entity, read_file};

use super::sync::{FILE_GONE, MISSING, READ, SourceRow, put_source};
use super::{KEY, store_source};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// The source of the demo entities.
pub const SOURCE: &str = "demo";

/// The source of the orphaned demo entity.
pub const ORPHAN_SOURCE: &str = "demo:altsystem";

/// A retired component whose `catalog-info.yaml` is gone.
const ORPHAN: &str = "apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: altkatalog
  title: Alter Katalog
  description: Der Vorgänger des OPAC, abgeschaltet; seine Beschreibung ist aus dem Repository entfernt.
spec:
  type: website
  lifecycle: deprecated
  owner: katalogdienste
  system: katalogsuche
";

fn demo_row<'a>(source: &'a str, path: &'a str, state: &'a str, problem: Option<&'a str>) -> SourceRow<'a> {
    SourceRow {
        source,
        project: None,
        unit: None,
        path,
        web_url: None,
        state,
        blob: None,
        problem,
        refused: &[],
        conflicts: &[],
    }
}

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &[],
        description: "A software catalog of two domains with systems, components, APIs and resources",
        seed: seed_catalog,
    }
}

fn seed_catalog(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let entities = entities_of(DEMO).map_err(|message| laravel::abort_with(500, message))?;
        store_source(SOURCE, &entities).await?;
        put_source(&demo_row(SOURCE, "demo/katalog", READ, None)).await?;
        let orphan = entities_of(ORPHAN).map_err(|message| laravel::abort_with(500, message))?;
        store_source(ORPHAN_SOURCE, &orphan).await?;
        put_source(&demo_row(ORPHAN_SOURCE, "demo/altkatalog", MISSING, Some(FILE_GONE))).await?;
        Ok(())
    })
}

/// The entities of a catalog file, or a message naming its first problem:
/// the demo set stores nothing rather than half a catalog.
fn entities_of(text: &str) -> Result<Vec<Entity>, String> {
    let read = read_file(text).map_err(|error| format!("demo catalog: {error}"))?;
    match read.problems.first() {
        Some((document, problem)) => Err(format!("demo catalog, document {document}: {problem}")),
        None => Ok(read.entities),
    }
}

#[cfg(test)]
#[path = "demo_tests.rs"]
mod tests;
