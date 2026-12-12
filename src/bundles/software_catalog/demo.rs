//! Demo set `software-catalog`: two domains of an invented library with
//! their systems, components, APIs and resources
//! (`ulb_bundle_software_catalog::DEMO`), stored through the same function
//! as every other source. Loaded only by `demo:seed`.

use ulb_bundle_software_catalog::{DEMO, Entity, read_file};

use super::{KEY, store_source};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// The source of the demo entities.
pub const SOURCE: &str = "demo";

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
