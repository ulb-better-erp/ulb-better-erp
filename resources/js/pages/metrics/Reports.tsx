import { type ReactNode, useState } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import { reportStateText, type ReportPeriod, type UnitReports } from '../../metrics/types';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, FieldError } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';
import { change } from '../../work-items/Panels';

interface Props {
    units: UnitReports[];
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

function PeriodRow({ unit, period }: { unit: UnitReports; period: ReportPeriod }) {
    const [error, setError] = useState<string | null>(null);
    const errorId = `metrics.report-error:${unit.id}-${period.period}`;
    return (
        <li className="flex flex-wrap items-center gap-2">
            <span className="font-semibold">{period.label}</span>
            <span className={muted}>{reportStateText(period)}</span>
            {period.report_id !== null && (
                <ActionLink
                    uiId={`metrics.report:${period.report_id}`}
                    label={t('metrics.reports.open', { label: period.label, unit: unit.name })}
                    href={`/service-metrics/reports/${period.report_id}`}
                    className="py-1 underline"
                >
                    {t('metrics.reports.open', { label: period.label, unit: unit.name })}
                </ActionLink>
            )}
            {period.may_release && (
                <ActionButton
                    uiId={`metrics.release:${unit.id}-${period.period}`}
                    label={t('metrics.reports.release', { label: period.label })}
                    onPress={() =>
                        void change(
                            () =>
                                command('POST', '/api/service-metrics/reports', {
                                    unit_id: unit.id,
                                    period: period.period,
                                }),
                            ['units'],
                            setError,
                        )
                    }
                    className={`${primaryAction} px-3 py-1`}
                />
            )}
            <FieldError id={errorId} error={error} className="w-full" />
        </li>
    );
}

// Metrics reports (issue 108, KPI-04, KPI-05): per unit the half years and years, released or not yet.
export default function Reports({ units }: Props) {
    return (
        <Page title={t('metrics.reports.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('metrics.reports.intro')}</p>
            {units.length === 0 && <p className="max-w-prose">{t('metrics.reports.none')}</p>}
            {units.map((unit) => (
                <section key={unit.id} aria-labelledby={`metrics-reports-${unit.id}`} className="mt-6">
                    <h2 id={`metrics-reports-${unit.id}`} className="text-lg font-semibold">
                        {t('metrics.reports.unit', { unit: unit.name })}
                    </h2>
                    <p className={muted}>{t(`metrics.reports.level.${unit.level}`)}</p>
                    <ul className="mt-2 flex flex-col gap-2">
                        {unit.periods.map((period) => (
                            <PeriodRow key={period.period} unit={unit} period={period} />
                        ))}
                    </ul>
                </section>
            ))}
        </Page>
    );
}

Reports.layout = (page: ReactNode) => <Shell>{page}</Shell>;
