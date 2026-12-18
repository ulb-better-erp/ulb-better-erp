// The heading part of the OKR pages (issues 98 and 99): the views and the periods, each a link of its own.
import { t } from '../i18n';
import { ActionLink } from '../ui/controls';
import { periodChoices } from './types';

const chip = 'rounded-md border px-2 py-1';
const chipOn = `${chip} border-sky-700 font-semibold`;
const chipOff = `${chip} border-zinc-300 dark:border-zinc-600`;

export type OkrView = 'objectives' | 'report' | 'roadmap';

const paths: Record<OkrView, string> = {
    objectives: '/okr',
    report: '/okr/check-ins',
    roadmap: '/okr/roadmap',
};

/** The links to the three views and to the periods of the current view. */
export default function Views({ view, period }: { view: OkrView; period: string }) {
    return (
        <>
            <nav aria-label={t('okr.views')} className="mb-3 flex flex-wrap items-center gap-2">
                {(Object.keys(paths) as OkrView[]).map((key) => (
                    <ActionLink
                        key={key}
                        uiId={`okr.view:${key}`}
                        label={t(`okr.view.${key}`)}
                        href={`${paths[key]}?period=${period}`}
                        aria-current={key === view ? 'page' : undefined}
                        className={key === view ? chipOn : chipOff}
                    >
                        {t(`okr.view.${key}`)}
                    </ActionLink>
                ))}
            </nav>
            <nav aria-label={t('okr.periods')} className="mb-2 flex flex-wrap items-center gap-2 text-sm">
                {periodChoices(period).map((choice) => {
                    const current = choice.key === period;
                    return (
                        <ActionLink
                            key={choice.key}
                            uiId={`okr.period-${view}:${choice.key}`}
                            label={t(`okr.showPeriod.${view}`, { label: choice.label })}
                            href={`${paths[view]}?period=${choice.key}`}
                            aria-current={current ? 'page' : undefined}
                            className={current ? chipOn : chipOff}
                        >
                            {choice.label}
                        </ActionLink>
                    );
                })}
            </nav>
        </>
    );
}
