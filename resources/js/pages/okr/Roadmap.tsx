import type { ReactNode } from 'react';

import { t } from '../../i18n';
import { itemsText, measuresIn, type Overview, type UnitOkr } from '../../okr/types';
import Views from '../../okr/Views';
import RefText from '../../references/RefText';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';

interface Props {
    overview: Overview;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

function Column({ unit, quarter, label }: { unit: UnitOkr; quarter: string | null; label: string }) {
    const entries = measuresIn(unit, quarter);
    return (
        <section
            aria-label={`${unit.name}: ${label}`}
            className="flex flex-col gap-2 rounded-md border border-zinc-300 p-2 dark:border-zinc-700"
        >
            <h4 className="font-semibold">{label}</h4>
            <ul className="flex flex-col gap-2 text-sm">
                {entries.map(({ objective, measure }) => (
                    <li key={measure.id} className="flex flex-col">
                        <RefText text={measure.title} />
                        <span className={muted}>
                            <RefText text={objective.reference} />
                        </span>
                        <span className={muted}>{itemsText(measure.items)}</span>
                    </li>
                ))}
            </ul>
        </section>
    );
}

// Measures and roadmap (issue 99, STR-09, STR-10): the measures of every unit by quarter, work items as numbers only.
export default function Roadmap({ overview }: Props) {
    const units = overview.units.filter((unit) => unit.objectives.some((objective) => objective.measures.length > 0));
    return (
        <Page title={t('okr.view.roadmap')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('okr.roadmap.intro')}</p>
            <Views view="roadmap" period={overview.period} />
            <h2 className="mt-4 text-xl font-semibold">{overview.label}</h2>
            {units.length === 0 && <p className="mt-2 max-w-prose">{t('okr.roadmap.none')}</p>}
            {units.map((unit) => {
                const unplanned = measuresIn(unit, null).length > 0;
                return (
                    <section key={unit.id} aria-labelledby={`okr-roadmap-${unit.id}`} className="mt-6">
                        <h3 id={`okr-roadmap-${unit.id}`} className="text-lg font-semibold">
                            {t('okr.roadmap.unit', { unit: unit.name })}
                        </h3>
                        <div className="mt-2 grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
                            {overview.quarters.map((quarter) => (
                                <Column key={quarter.key} unit={unit} quarter={quarter.key} label={quarter.label} />
                            ))}
                            {unplanned && <Column unit={unit} quarter={null} label={t('okr.unplanned')} />}
                        </div>
                    </section>
                );
            })}
        </Page>
    );
}

Roadmap.layout = (page: ReactNode) => <Shell>{page}</Shell>;
