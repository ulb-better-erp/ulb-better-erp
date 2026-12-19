// The tiles of the metrics of one service, shared by the live page and the released reports (issues 107, 108).
import { t } from '../i18n';
import {
    availabilityText,
    cadenceText,
    responseText,
    spanText,
    type Dora,
    type HealthView,
    type Median,
} from './types';

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

/** One metric: its name, its value in words, and what it rests on. */
export function Tile({ title, value, basis }: { title: string; value: string; basis: string | null }) {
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

/** The four DORA keys in words, each with what it rests on. */
export function DoraTiles({ dora }: { dora: Dora }) {
    const days = String(dora.window_days);
    const lead = median(dora.lead_time, (count) => t('metrics.leadTime.basis', { count }));
    const restore = median(dora.time_to_restore, (count) => t('metrics.restore.basis', { count }));
    const failure = dora.change_failure;
    return (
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
    );
}

/** Availability and response time from Grafana (KPI-03). */
export function HealthTiles({ health }: { health: HealthView }) {
    const value = (shown: number | null | undefined, text: (value: number) => string) =>
        shown === null || shown === undefined ? t('metrics.noData') : text(shown);
    return (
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
    );
}
