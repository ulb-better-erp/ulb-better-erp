//! Demo set `bi-platform` (#370): two datasets over services of the demo
//! catalog, registered through the same function as the command. The OPAC
//! holds V2 data and belongs to Team 1.1.1, so its dataset needs a V2
//! clearance there; the harvester has no extra information, so it counts
//! as V2 owned by the root.

use ulb_bundle_bi_platform::{self as rules, DatasetInput};

use super::{BiDataset, KEY, register};
use crate::identity::demo::{ADMIN, account};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Key, title, description and sources of the demo datasets.
const DATASETS: [(&str, &str, &str, &[&str]); 2] = [
    (
        "opac_tickets_per_day",
        "Tickets des OPAC je Tag",
        "Eingegangene und gelöste Tickets des OPAC je Tag (Demo).",
        &["component:default/opac"],
    ),
    (
        "harvested_records_per_month",
        "Geerntete Datensätze je Monat",
        "Vom Harvester übernommene Datensätze je Monat und Quelle (Demo).",
        &["component:default/harvester"],
    ),
];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org", "software-catalog"],
        description: "Two BI datasets: OPAC tickets per day (V2 data of Team 1.1.1) and harvested records per month",
        seed: seed_datasets,
    }
}

fn seed_datasets(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let admin = account(ADMIN).await?;
        for (key, title, description, sources) in DATASETS {
            if BiDataset::first_where(BiDataset::key.eq(key)).await?.is_some() {
                continue;
            }
            let dataset = rules::check(&DatasetInput {
                key: key.to_owned(),
                title: title.to_owned(),
                description: description.to_owned(),
                sources: sources.iter().map(|source| (*source).to_owned()).collect(),
            })
            .map_err(|error| laravel::abort_with(500, format!("demo dataset {key}: {error}")))?;
            register(admin.id, &dataset).await?;
        }
        Ok(())
    })
}
