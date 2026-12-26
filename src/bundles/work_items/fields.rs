//! Fields of work items for board axes and filters (#219, BRF-01): state,
//! blocked, measure and the items that block it (several values).

use std::collections::BTreeMap;

use ulb_bundle_work_items::links::Stored;

use super::{KEY, Measure, MeasurePart, WorkItemLink};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::fields::{CardField, FieldFuture, FieldValue, ItemValues};

fn value(key: &str, label: &str) -> FieldValue {
    FieldValue {
        key: key.to_owned(),
        label: label.to_owned(),
    }
}

const STATES: [(&str, &str); 2] = [("opened", "Offen"), ("closed", "Erledigt")];
const BLOCKED: [(&str, &str); 2] = [("blocked", "Blockiert"), ("free", "Nicht blockiert")];

fn label(pairs: &[(&str, &str)], key: &str) -> String {
    pairs
        .iter()
        .find(|(known, _)| *known == key)
        .map_or_else(|| key.to_owned(), |(_, label)| (*label).to_owned())
}

inventory::submit! {
    CardField { bundle: KEY, key: "work_items.state", label: "Status", multi: false, values: states, options: |_| {
        Box::pin(async { Ok(STATES.iter().map(|(key, label)| value(key, label)).collect()) })
    } }
}

fn states(ids: &[u64]) -> FieldFuture<'_, ItemValues> {
    Box::pin(async move {
        Ok(WorkItem::query()
            .filter(WorkItem::id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .map(|item| (item.id, vec![value(&item.state, &label(&STATES, &item.state))]))
            .collect())
    })
}

inventory::submit! {
    CardField { bundle: KEY, key: "work_items.blocked", label: "Blockiert", multi: false, values: blocked, options: |_| {
        Box::pin(async { Ok(BLOCKED.iter().map(|(key, label)| value(key, label)).collect()) })
    } }
}

fn blocked(ids: &[u64]) -> FieldFuture<'_, ItemValues> {
    Box::pin(async move {
        let blocked = super::links::blocked_among(ids).await?;
        Ok(ids
            .iter()
            .map(|id| {
                let key = if blocked.contains(id) { "blocked" } else { "free" };
                (*id, vec![value(key, &label(&BLOCKED, key))])
            })
            .collect())
    })
}

inventory::submit! {
    CardField { bundle: KEY, key: "work_items.measure", label: "Maßnahme", multi: false, values: measures, options: measure_options }
}

fn measures(ids: &[u64]) -> FieldFuture<'_, ItemValues> {
    Box::pin(async move {
        let parts = MeasurePart::query()
            .filter(MeasurePart::work_item_id.is_in(ids))
            .get()
            .await?;
        let titles = titles(parts.iter().map(|part| part.measure_id).collect()).await?;
        let mut values: BTreeMap<u64, Vec<FieldValue>> = BTreeMap::new();
        for part in parts {
            if let Some(title) = titles.get(&part.measure_id) {
                values
                    .entry(part.work_item_id)
                    .or_default()
                    .push(value(&part.measure_id.to_string(), title));
            }
        }
        Ok(values)
    })
}

fn measure_options(team: u64) -> FieldFuture<'static, Vec<FieldValue>> {
    Box::pin(async move {
        let parts = MeasurePart::query()
            .filter(MeasurePart::org_unit_id.eq(team))
            .get()
            .await?;
        let titles = titles(parts.iter().map(|part| part.measure_id).collect()).await?;
        Ok(titles
            .into_iter()
            .map(|(id, title)| value(&id.to_string(), &title))
            .collect())
    })
}

async fn titles(ids: Vec<u64>) -> laravel::Result<BTreeMap<u64, String>> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok(Measure::query()
        .filter(Measure::id.is_in(ids))
        .get()
        .await?
        .into_iter()
        .map(|measure| (measure.id, measure.title))
        .collect())
}

inventory::submit! {
    CardField {
        bundle: KEY, key: "work_items.blockers", label: "Blockiert durch", multi: true, values: blockers,
        options: |_| Box::pin(async { Ok(Vec::new()) }),
    }
}

fn blockers(ids: &[u64]) -> FieldFuture<'_, ItemValues> {
    Box::pin(async move {
        let links = WorkItemLink::query()
            .filter(WorkItemLink::to_item_id.is_in(ids) & WorkItemLink::kind.eq(Stored::Blocks.key()))
            .order_by(WorkItemLink::from_item_id)
            .get()
            .await?;
        let from: Vec<u64> = links.iter().map(|link| link.from_item_id).collect();
        let titles: BTreeMap<u64, String> = if from.is_empty() {
            BTreeMap::new()
        } else {
            WorkItem::query()
                .filter(WorkItem::id.is_in(from))
                .get()
                .await?
                .into_iter()
                .map(|item| (item.id, item.title))
                .collect()
        };
        let mut values: BTreeMap<u64, Vec<FieldValue>> = BTreeMap::new();
        for link in links {
            let title = titles.get(&link.from_item_id).cloned().unwrap_or_default();
            values.entry(link.to_item_id).or_default().push(value(
                &link.from_item_id.to_string(),
                &format!("WI-{} {title}", link.from_item_id),
            ));
        }
        Ok(values)
    })
}

#[cfg(test)]
mod tests {
    use super::{BLOCKED, STATES, label};

    #[test]
    fn a_value_is_labelled_by_its_pair_or_by_its_key() {
        assert_eq!(label(&STATES, "opened"), "Offen");
        assert_eq!(label(&BLOCKED, "free"), "Nicht blockiert");
        assert_eq!(label(&STATES, "locked"), "locked");
    }
}
