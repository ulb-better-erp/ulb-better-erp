import { type FormEvent, useState } from 'react';

import { command } from '../http/command';
import { t } from '../i18n';
import RefText from '../references/RefText';
import { ActionButton, ActionLink, Field, FieldError } from '../ui/controls';
import { clearSent } from '../ui/fields';
import { primaryAction } from '../ui/surfaces';
import { fullPagePath } from './detailMode';
import { forecastText, type Measure } from './measure';
import { change } from './Panels';

const field = 'rounded-md border border-zinc-300 bg-white px-2 py-1 font-mono dark:border-zinc-700 dark:bg-zinc-900';
const plainButton = 'rounded-md border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600';

// The measure across teams (WI-09): one work item per team, the forecast of the slowest part.
export function MeasurePanel({
    number,
    measure,
    mayWrite,
}: {
    number: number;
    measure: Measure | null;
    mayWrite: boolean;
}) {
    const [error, setError] = useState<string | null>(null);
    const [title, setTitle] = useState('');
    const own = measure?.parts.find((part) => part.number === number);
    const [day, setDay] = useState(own?.forecast_on ?? '');
    const [joining, setJoining] = useState('');
    const base = `/api/work-items/${number}/measure`;
    const noRight = mayWrite ? null : t('workItems.noWriteRight');
    const start = (event: FormEvent) => {
        event.preventDefault();
        const sent = title;
        void change(() => command('POST', base, { title: sent }), ['measure'], setError).then(
            (done) => done && setTitle(clearSent(sent)),
        );
    };
    if (measure === null) {
        return (
            <>
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noMeasure')}</p>
                <form onSubmit={start} className="mt-4 flex flex-wrap items-end gap-2">
                    <label className="flex flex-col gap-1">
                        <span className="text-sm">{t('workItems.measureTitle')}</span>
                        <Field
                            uiId="work-items.measure-title"
                            label={t('workItems.measureTitle')}
                            labelled
                            error={error}
                            errorId="work-items.measure-error"
                            value={title}
                            maxLength={200}
                            onChange={(event) => setTitle(event.target.value)}
                            disabled={!mayWrite}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="work-items.start-measure"
                        label={t('workItems.startMeasure')}
                        type="submit"
                        disabledReason={noRight}
                        className={`${primaryAction} px-3 py-1.5`}
                    />
                    <FieldError id="work-items.measure-error" error={error} className="w-full" />
                </form>
            </>
        );
    }
    const add = () => {
        const sent = joining;
        void change(() => command('POST', `${base}/parts`, { item: Number(sent) }), ['measure'], setError).then(
            (done) => done && setJoining(clearSent(sent)),
        );
    };
    const save = () =>
        void change(
            () => command('PATCH', base, { forecast_on: day.trim() === '' ? null : day.trim() }),
            ['measure'],
            setError,
        );
    return (
        <>
            <p className="font-semibold">{measure.title}</p>
            <p className="mb-2 text-sm">{forecastText(measure.forecast)}</p>
            <ul aria-label={t('workItems.measureParts')} className="flex flex-col gap-2 text-sm">
                {measure.parts.map((part) => (
                    <li key={part.item} className="flex flex-wrap items-center gap-2">
                        <ActionLink
                            uiId={`work-items.part:${part.item}`}
                            label={`${part.item} ${part.title}`}
                            href={fullPagePath(part.number)}
                            className="inline-flex py-1 underline"
                        />
                        <RefText text={part.team} />
                        <span>
                            {part.forecast_on === null
                                ? t('workItems.noPartForecast')
                                : t('workItems.partForecast', { date: part.forecast_on })}
                        </span>
                    </li>
                ))}
            </ul>
            {measure.hidden > 0 && (
                <p className="mt-2 text-sm text-zinc-700 dark:text-zinc-300">
                    {t('workItems.measureHidden', { count: String(measure.hidden) })}
                </p>
            )}
            <div className="mt-4 flex flex-wrap items-end gap-2">
                <label className="flex flex-col gap-1">
                    <span className="text-sm">{t('workItems.forecastField')}</span>
                    <Field
                        uiId="work-items.forecast"
                        label={t('workItems.forecastField')}
                        labelled
                        error={error}
                        errorId="work-items.measure-error"
                        value={day}
                        maxLength={10}
                        onChange={(event) => setDay(event.target.value)}
                        disabled={!mayWrite}
                        className={field}
                    />
                </label>
                <ActionButton
                    uiId="work-items.save-forecast"
                    label={t('workItems.saveForecast')}
                    disabledReason={noRight}
                    onPress={save}
                    className={plainButton}
                />
                <ActionButton
                    uiId="work-items.leave-measure"
                    label={t('workItems.leaveMeasure')}
                    disabledReason={noRight}
                    onPress={() => void change(() => command('DELETE', base), ['measure'], setError)}
                    className={plainButton}
                />
            </div>
            <div className="mt-4 flex flex-wrap items-end gap-2">
                <label className="flex flex-col gap-1">
                    <span className="text-sm">{t('workItems.addPart')}</span>
                    <Field
                        uiId="work-items.add-part"
                        label={t('workItems.addPart')}
                        labelled
                        error={error}
                        errorId="work-items.measure-error"
                        inputMode="numeric"
                        value={joining}
                        onChange={(event) => setJoining(event.target.value.trim())}
                        disabled={!mayWrite}
                        className={field}
                    />
                </label>
                <ActionButton
                    uiId="work-items.add-part-submit"
                    label={t('workItems.addPartSubmit')}
                    disabledReason={noRight}
                    onPress={add}
                    className={plainButton}
                />
                <FieldError id="work-items.measure-error" error={error} className="w-full" />
            </div>
        </>
    );
}
