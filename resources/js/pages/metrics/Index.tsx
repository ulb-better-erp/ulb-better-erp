import type { ReactNode } from 'react';

import { t } from '../../i18n';
import { DoraTiles, HealthTiles } from '../../metrics/Tiles';
import { servicePath, type Metrics, type ServiceView } from '../../metrics/types';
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

function Delivery({ metrics }: { metrics: Metrics }) {
    return (
        <section aria-labelledby="metrics-delivery">
            <h2 id="metrics-delivery" className="mt-6 mb-2 text-lg font-semibold">
                {t('metrics.delivery')}
            </h2>
            <DoraTiles dora={metrics.dora} />
        </section>
    );
}

/** Availability and response time from Grafana (KPI-03), with the service's dashboard. */
function ServiceHealth({ metrics }: { metrics: Metrics }) {
    const { health, dashboard } = metrics;
    if (health === null && dashboard === null) return null;
    return (
        <section aria-labelledby="metrics-service">
            <h2 id="metrics-service" className="mt-6 mb-2 text-lg font-semibold">
                {t('metrics.service')}
            </h2>
            {health !== null && <HealthTiles health={health} />}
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
