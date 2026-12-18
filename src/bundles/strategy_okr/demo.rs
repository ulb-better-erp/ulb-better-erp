//! Demo set `strategy-okr`: the strategy of the Direktion for the current
//! year, broken down through Dezernat 1 to Abteilung 1.1 with key results,
//! measures and the release by the Dezernat; the Stabsreferat keeps an
//! objective of its own, not yet released. An objective is found by its
//! unit, period and title, so a second run adds nothing. Loaded only by
//! `demo:seed`.

use ulb_bundle_strategy_okr::milli;

use super::{KEY, OkrKeyResult, OkrMeasure, OkrMeasureItem, OkrObjective};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// A key result: title, unit, baseline, target, value reached.
type Result = (&'static str, &'static str, f64, f64, Option<f64>);

/// A measure: title, the quarter of the year it is planned for, titles of
/// its demo work items.
type Step = (&'static str, u8, &'static [&'static str]);

/// An objective: unit, title, index of the objective it contributes to,
/// key results, measures.
type Plan = (
    &'static str,
    &'static str,
    Option<usize>,
    &'static [Result],
    &'static [Step],
);

const PLANS: [Plan; 4] = [
    ("Direktion", "Offene Wissenschaft stärken", None, &[], &[]),
    (
        "Dezernat 1",
        "Bestände frei und dauerhaft zugänglich machen",
        Some(0),
        &[("Anteil frei zugänglicher Digitalisate", "%", 40.0, 70.0, Some(52.0))],
        &[],
    ),
    (
        "Abteilung 1.1",
        "Katalog als Linked Data anbieten",
        Some(1),
        &[
            ("Datensätze als RDF abrufbar", "%", 0.0, 80.0, Some(20.0)),
            ("Antwortzeit der Katalogsuche", "ms", 1200.0, 500.0, Some(900.0)),
        ],
        &[
            (
                "Altdaten der Katalogsuche migrieren",
                1,
                &["Katalogexport beschleunigen", "Normdaten nachladen"],
            ),
            ("Schnittstelle für Linked Data bereitstellen", 2, &[]),
        ],
    ),
    (
        "Stabsreferat",
        "Strategieprozess jährlich moderieren",
        None,
        &[("Workshops mit allen Dezernaten", "Anzahl", 0.0, 4.0, Some(1.0))],
        &[],
    ),
];

/// The note of every demo check-in.
const CHECK_IN_NOTE: &str = "Gemeinsamer Check-in des Teams: auf Kurs.";

/// Units whose OKR the unit above has released.
const RELEASED: [&str; 2] = ["Dezernat 1", "Abteilung 1.1"];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-org", "gitlab-sync"],
        description: "Strategy of the Direktion for the current year, objectives of Dezernat 1 and Abteilung 1.1 \
            with key results, check-ins and measures on the roadmap with work items (released), an own objective \
            of the Stabsreferat (not yet released)",
        seed: seed_okr,
    }
}

fn number(value: f64) -> laravel::Result<i64> {
    milli(value).map_err(|error| laravel::abort_with(500, error.to_string()))
}

async fn unit_id(name: &str) -> laravel::Result<u64> {
    Ok(crate::org::unit_by_ref(name)
        .await?
        .map_err(|problem| laravel::abort_with(500, problem))?
        .id)
}

fn seed_okr(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let period = super::this_year();
        let mut ids: Vec<u64> = Vec::with_capacity(PLANS.len());
        for (unit, title, contributes_to, results, measures) in PLANS {
            let unit = unit_id(unit).await?;
            let existing = OkrObjective::query()
                .filter(OkrObjective::org_unit_id.eq(unit))
                .filter(OkrObjective::period.eq(period.as_str()))
                .filter(OkrObjective::title.eq(title))
                .first()
                .await?;
            if let Some(objective) = existing {
                ids.push(objective.id);
                continue;
            }
            let objective = laravel::model::create!(OkrObjective {
                org_unit_id: unit,
                period: period.clone(),
                title: title,
                description: String::new(),
                contributes_to: contributes_to.and_then(|index| ids.get(index).copied()),
                created_by: None::<u64>,
                updated_by: None::<u64>,
            })
            .await?;
            for (title, unit, baseline, target, current) in results {
                let result = laravel::model::create!(OkrKeyResult {
                    objective_id: objective.id,
                    title: *title,
                    unit: *unit,
                    baseline_milli: number(*baseline)?,
                    target_milli: number(*target)?,
                    current_milli: current.map(number).transpose()?,
                    created_by: None::<u64>,
                    updated_by: None::<u64>,
                })
                .await?;
                if let Some(current) = current {
                    super::report::record_check_in(result.id, number(*current)?, CHECK_IN_NOTE, None).await?;
                }
            }
            for (title, quarter, items) in measures {
                let measure = laravel::model::create!(OkrMeasure {
                    objective_id: objective.id,
                    title: *title,
                    description: String::new(),
                    quarter: Some(format!("{period}-Q{quarter}")),
                    created_by: None::<u64>,
                })
                .await?;
                for item in *items {
                    let item = WorkItem::first_where(WorkItem::title.eq(*item))
                        .await?
                        .ok_or_else(|| laravel::abort_with(500, format!("demo work item `{item}` is missing")))?;
                    laravel::model::create!(OkrMeasureItem {
                        measure_id: measure.id,
                        work_item_id: item.id,
                    })
                    .await?;
                }
            }
            ids.push(objective.id);
        }
        let now = laravel::now().timestamp();
        for unit in RELEASED {
            let unit = unit_id(unit).await?.cast_signed();
            laravel::db::query!(
                "INSERT INTO okr_releases (org_unit_id, period, created_at, updated_at)
                 VALUES ({unit}, {period}, {now}, {now})
                 ON CONFLICT (org_unit_id, period) DO NOTHING"
            )
            .statement()
            .await?;
        }
        Ok(())
    })
}
