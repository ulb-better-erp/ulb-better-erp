import type { ReactNode } from 'react';

import { t } from '../../i18n';
import {
    availabilityText,
    cadenceText,
    responseText,
    servicePath,
    spanText,
    type Median,
    type Metrics,
    type ServiceView,
} from '../../metrics/types';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { uiKey } from '../../ui/registry';
import { ActionAnchor, ActionLink } from '../../ui/controls';

interface Props {
    services: ServiceView[];
    metrics: Metrics | null;
}

const chip = 'rounded-md border px-2 py-1';
const chipOn = `${chip} border-sky-700 font-semibold`;
const chipOff = `${chip} border-zinc-300 dark:border-zinc-600`;
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

/** One metric: its name, its value in words, and what it rests on. */
function Tile({ title, value, basis }: { title: string; value: string; basis: string | null }) {
    return (
        <li className="flex flex-col gap-2 rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
            <h3 className="font-semibold">{title}</h3>
            <p className="text-2xl font-semibold">{value}</p>
            {basis !== null && <p className={muted}>{basis}</p>}
        </li>
    );
}

function median(value: Median | null, basis: (count: string) => string): { value: string; basis: string | null } {
    return value === null
        ? { value: t('metrics.noData'), basis: null }
        : { value: spanText(value.span), basis: basis(String(value.count)) };
}

function Delivery({ metrics }: { metrics: Metrics }) {
    const { dora } = metrics;
    const days = String(dora.window_days);
    const lead = median(dora.lead_time, (count) => t('metrics.leadTime.basis', { count }));
    const restore = median(dora.time_to_restore, (count) => t('metrics.restore.basis', { count }));
    const failure = dora.change_failure;
    return (
        <section aria-labelledby="metrics-delivery">
            <h2 id="metrics-delivery" className="mt-6 mb-2 text-lg font-semibold">
                {t('metrics.delivery')}
            </h2>
            <ul className="flex flex-col gap-2">
                <Tile
                    title={t('metrics.frequency.title')}
                    value={cadenceText(dora.frequency.cadence)}
                    basis={t('metrics.frequency.basis', { days, count: String(dora.frequency.deployments) })}
                />
                <Tile title={t('metrics.leadTime.title')} {...lead} />
                <Tile
                    title={t('metrics.changeFailure.title')}
                    value={
                        failure === null
                            ? t('metrics.noData')
                            : t('metrics.changeFailure.value', { percent: String(failure.percent) })
                    }
                    basis={
                        failure === null
                            ? null
                            : t('metrics.changeFailure.basis', {
                                  incidents: String(failure.incidents),
                                  deployments: String(failure.deployments),
                              })
                    }
                />
                <Tile title={t('metrics.restore.title')} {...restore} />
            </ul>
        </section>
    );
}

/** Availability and response time from Grafana (KPI-03), with the service's dashboard. */
function ServiceHealth({ metrics }: { metrics: Metrics }) {
    const { health, dashboard } = metrics;
    if (health === null && dashboard === null) return null;
    const value = (shown: number | null | undefined, text: (value: number) => string) =>
        shown === null || shown === undefined ? t('metrics.noData') : text(shown);
    return (
        <section aria-labelledby="metrics-service">
            <h2 id="metrics-service" className="mt-6 mb-2 text-lg font-semibold">
                {t('metrics.service')}
            </h2>
            {health !== null && (
                <ul className="flex flex-col gap-2">
                    <Tile
                        title={t('metrics.availability.title')}
                        value={value(health.availability_permille, availabilityText)}
                        basis={t('metrics.fromGrafana')}
                    />
                    <Tile
                        title={t('metrics.responseTime.title')}
                        value={value(health.response_ms, responseText)}
                        basis={t('metrics.fromGrafana')}
                    />
                </ul>
            )}
            {health?.problem != null && (
                <p className={`${muted} mt-2`}>{t('metrics.grafanaFailed', { problem: health.problem })}</p>
            )}
            {dashboard !== null && (
                <ActionAnchor
                    uiId="metrics.grafana"
                    label={t('metrics.openGrafana')}
                    href={dashboard}
                    rel="noopener noreferrer"
                    className="mt-2 inline-block py-1 underline"
                >
                    {t('metrics.openGrafana')}
                </ActionAnchor>
            )}
        </section>
    );
}

function Projects({ metrics }: { metrics: Metrics }) {
    return (
        <section aria-labelledby="metrics-projects">
            <h2 id="metrics-projects" className="mt-6 mb-2 text-lg font-semibold">
                {t('metrics.projects')}
            </h2>
            <ul className="flex flex-col gap-2">
                {metrics.projects.map((project) => (
                    <li key={project.path}>
                        <span className="font-mono">{project.path}</span>
                        {project.problem !== null && (
                            <p className={muted}>{t('metrics.readFailed', { problem: project.problem })}</p>
                        )}
                    </li>
                ))}
            </ul>
            {metrics.unread.length > 0 && (
                <p className={`${muted} mt-2`}>{t('metrics.notRead', { paths: metrics.unread.join(', ') })}</p>
            )}
        </section>
    );
}

// Metrics per service (issue 107, KPI-01, KPI-02): DORA from GitLab in plain words, for the owning team's lead.
export default function Index({ services, metrics }: Props) {
    if (services.length === 0 || metrics === null) {
        return (
            <Page title={t('metrics.title')}>
                <p className="max-w-prose">{t('metrics.none')}</p>
            </Page>
        );
    }
    const shown = metrics.service;
    return (
        <Page title={t('metrics.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">
                {t('metrics.intro', { days: String(metrics.dora.window_days) })}
            </p>
            <nav aria-label={t('metrics.services')} className="mb-2 flex flex-wrap items-center gap-2 text-sm">
                {services.map((service) => {
                    const current = service.namespace === shown.namespace && service.name === shown.name;
                    return (
                        <ActionLink
                            key={`${service.namespace}/${service.name}`}
                            uiId={`metrics.service:${uiKey(`${service.namespace}/${service.name}`)}`}
                            label={t('metrics.open', { title: service.title })}
                            href={servicePath(service)}
                            aria-current={current ? 'page' : undefined}
                            className={current ? chipOn : chipOff}
                        >
                            {service.title}
                        </ActionLink>
                    );
                })}
            </nav>
            {shown.team !== null && <p className={muted}>{t('metrics.team', { team: shown.team })}</p>}
            <Delivery metrics={metrics} />
            <ServiceHealth metrics={metrics} />
            <Projects metrics={metrics} />
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
