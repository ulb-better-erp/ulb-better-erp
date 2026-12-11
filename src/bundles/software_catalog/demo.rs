//! Demo set `software-catalog`: two domains of an invented library with
//! their systems, components, APIs and resources
//! (`ulb_bundle_software_catalog::DEMO`), stored through the same function
//! as every other source. Loaded only by `demo:seed`.

use ulb_bundle_software_catalog::{DEMO, read_file};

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
        let read = read_file(DEMO).map_err(|error| laravel::abort_with(500, error.to_string()))?;
        if let Some((document, problem)) = read.problems.first() {
            return Err(laravel::abort_with(
                500,
                format!("demo catalog, document {document}: {problem}"),
            ));
        }
        store_source(SOURCE, &read.entities).await?;
        Ok(())
    })
}
