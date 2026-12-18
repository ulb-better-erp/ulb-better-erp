import type { ReactNode } from 'react';

import { t } from '../../i18n';
import { DoraTiles, HealthTiles } from '../../metrics/Tiles';
import type { Report as ReportData } from '../../metrics/types';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionLink } from '../../ui/controls';

interface Props {
    report: ReportData;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

// One released metrics report (issue 108, KPI-04): its services with the metrics as of the release day.
export default function Report({ report }: Props) {
    return (
        <Page title={t('metrics.reports.report', { label: report.label, unit: report.unit })}>
            <p className="mb-2">{t('metrics.reports.asOf', { date: report.released_on })}</p>
            <ActionLink
                uiId="metrics.reports-back"
                label={t('metrics.reports.back')}
                href="/service-metrics/reports"
                className="py-1 underline"
            >
                {t('metrics.reports.back')}
            </ActionLink>
            {report.services.length === 0 && <p className="mt-4 max-w-prose">{t('metrics.reports.noServices')}</p>}
            {report.services.map((service) => (
                <section
                    key={`${service.namespace}/${service.name}`}
                    aria-labelledby={`report-${service.namespace}-${service.name}`}
                    className="mt-6"
                >
                    <h2 id={`report-${service.namespace}-${service.name}`} className="text-lg font-semibold">
                        {service.title}
                    </h2>
                    {service.team !== null && <p className={muted}>{t('metrics.team', { team: service.team })}</p>}
                    <div className="mt-2 flex flex-col gap-4">
                        <DoraTiles dora={service.dora} />
                        {service.health !== null && <HealthTiles health={service.health} />}
                    </div>
                </section>
            ))}
        </Page>
    );
}

Report.layout = (page: ReactNode) => <Shell>{page}</Shell>;
