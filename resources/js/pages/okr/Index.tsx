import { type FormEvent, type ReactNode, useState } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import {
    contributionChoices,
    keyResultText,
    periodChoices,
    releaseText,
    type KeyResult,
    type Objective,
    type Overview,
    type UnitOkr,
} from '../../okr/types';
import RefText from '../../references/RefText';
import Icon from '../../ui/Icon';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Field, FieldError, Select } from '../../ui/controls';
import { clearSent } from '../../ui/fields';
import { primaryAction } from '../../ui/surfaces';
import { change } from '../../work-items/Panels';

interface Props {
    overview: Overview;
}

const chip = 'rounded-md border px-2 py-1';
const chipOn = `${chip} border-sky-700 font-semibold`;
const chipOff = `${chip} border-zinc-300 dark:border-zinc-600`;
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const field = 'rounded-md border border-zinc-300 bg-white px-2 py-1 dark:border-zinc-700 dark:bg-zinc-900';
const plainButton = 'rounded-md border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600';

/** One key result with its progress and, for a writer, the check-in of the value reached. */
function KeyResultRow({ result, mayWrite }: { result: KeyResult; mayWrite: boolean }) {
    const [current, setCurrent] = useState(result.current === null ? '' : String(result.current));
    const [error, setError] = useState<string | null>(null);
    const errorId = `okr.result-error:${result.id}`;
    const save = () =>
        void change(
            () =>
                command('PATCH', `/api/okr/key-results/${result.id}`, {
                    current: current.trim() === '' ? null : Number(current.replace(',', '.')),
                }),
            ['overview'],
            setError,
        );
    return (
        <li className="flex flex-col gap-1">
            <span>
                {result.title}: {keyResultText(result)}
            </span>
            <progress
                max={100}
                value={result.progress}
                aria-label={t('okr.progress', { percent: String(result.progress) })}
            />
            {mayWrite && (
                <div className="flex flex-wrap items-end gap-2">
                    <Field
                        uiId={`okr.current:${result.id}`}
                        label={t('okr.current', { title: result.title })}
                        error={error}
                        errorId={errorId}
                        inputMode="decimal"
                        value={current}
                        onChange={(event) => setCurrent(event.target.value)}
                        className={field}
                    />
                    <ActionButton
                        uiId={`okr.check-in:${result.id}`}
                        label={t('okr.checkIn')}
                        onPress={save}
                        className={plainButton}
                    />
                    <ActionButton
                        uiId={`okr.delete-result:${result.id}`}
                        label={t('okr.deleteResult', { title: result.title })}
                        onPress={() =>
                            void change(
                                () => command('DELETE', `/api/okr/key-results/${result.id}`),
                                ['overview'],
                                setError,
                            )
                        }
                        className={plainButton}
                    >
                        <Icon name="remove" />
                    </ActionButton>
                    <FieldError id={errorId} error={error} className="w-full" />
                </div>
            )}
        </li>
    );
}

/** The forms below an objective: a key result and a measure. */
function ObjectiveForms({ objective }: { objective: Objective }) {
    const [error, setError] = useState<string | null>(null);
    const [title, setTitle] = useState('');
    const [unit, setUnit] = useState('');
    const [baseline, setBaseline] = useState('');
    const [target, setTarget] = useState('');
    const [measure, setMeasure] = useState('');
    const errorId = `okr.objective-error:${objective.id}`;
    const number = (text: string) => Number(text.replace(',', '.'));
    const addResult = (event: FormEvent) => {
        event.preventDefault();
        const sent = title;
        void change(
            () =>
                command('POST', `/api/okr/objectives/${objective.id}/key-results`, {
                    title: sent,
                    unit,
                    baseline: number(baseline),
                    target: number(target),
                }),
            ['overview'],
            setError,
        ).then((done) => done && setTitle(clearSent(sent)));
    };
    const addMeasure = (event: FormEvent) => {
        event.preventDefault();
        const sent = measure;
        void change(
            () => command('POST', `/api/okr/objectives/${objective.id}/measures`, { title: sent }),
            ['overview'],
            setError,
        ).then((done) => done && setMeasure(clearSent(sent)));
    };
    const labelled = (label: string, input: ReactNode) => (
        <label className="flex flex-col gap-1">
            <span className="text-sm">{label}</span>
            {input}
        </label>
    );
    return (
        <div className="mt-2 flex flex-col gap-2">
            <form onSubmit={addResult} className="flex flex-wrap items-end gap-2">
                {labelled(
                    t('okr.resultTitle'),
                    <Field
                        uiId={`okr.result-title:${objective.id}`}
                        label={t('okr.resultTitle')}
                        labelled
                        error={error}
                        errorId={errorId}
                        value={title}
                        maxLength={200}
                        onChange={(event) => setTitle(event.target.value)}
                        className={field}
                    />,
                )}
                {labelled(
                    t('okr.resultUnit'),
                    <Field
                        uiId={`okr.result-unit:${objective.id}`}
                        label={t('okr.resultUnit')}
                        labelled
                        value={unit}
                        maxLength={40}
                        onChange={(event) => setUnit(event.target.value)}
                        className={`${field} w-24`}
                    />,
                )}
                {labelled(
                    t('okr.baseline'),
                    <Field
                        uiId={`okr.baseline:${objective.id}`}
                        label={t('okr.baseline')}
                        labelled
                        inputMode="decimal"
                        value={baseline}
                        onChange={(event) => setBaseline(event.target.value)}
                        className={`${field} w-24`}
                    />,
                )}
                {labelled(
                    t('okr.target'),
                    <Field
                        uiId={`okr.target:${objective.id}`}
                        label={t('okr.target')}
                        labelled
                        inputMode="decimal"
                        value={target}
                        onChange={(event) => setTarget(event.target.value)}
                        className={`${field} w-24`}
                    />,
                )}
                <ActionButton
                    uiId={`okr.add-result:${objective.id}`}
                    label={t('okr.addResult')}
                    type="submit"
                    className={plainButton}
                />
            </form>
            <form onSubmit={addMeasure} className="flex flex-wrap items-end gap-2">
                {labelled(
                    t('okr.measureTitle'),
                    <Field
                        uiId={`okr.measure-title:${objective.id}`}
                        label={t('okr.measureTitle')}
                        labelled
                        error={error}
                        errorId={errorId}
                        value={measure}
                        maxLength={200}
                        onChange={(event) => setMeasure(event.target.value)}
                        className={field}
                    />,
                )}
                <ActionButton
                    uiId={`okr.add-measure:${objective.id}`}
                    label={t('okr.addMeasure')}
                    type="submit"
                    className={plainButton}
                />
            </form>
            <FieldError id={errorId} error={error} />
        </div>
    );
}

function ObjectiveCard({ objective, mayWrite }: { objective: Objective; mayWrite: boolean }) {
    const [error, setError] = useState<string | null>(null);
    return (
        <li
            id={objective.reference}
            className="flex flex-col gap-2 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
        >
            <h4 className="font-semibold">
                <RefText text={objective.reference} /> {objective.title}
            </h4>
            {objective.contributes_to !== null && (
                <p className={muted}>
                    <RefText text={t('okr.contributesTo', { target: objective.contributes_to.reference })} />
                </p>
            )}
            {objective.description !== '' && (
                <p className="max-w-prose whitespace-pre-line">
                    <RefText text={objective.description} />
                </p>
            )}
            <p className={muted}>{t('okr.progress', { percent: String(objective.progress) })}</p>
            {objective.key_results.length > 0 && (
                <ul
                    aria-label={t('okr.keyResults', { title: objective.title })}
                    className="flex flex-col gap-2 text-sm"
                >
                    {objective.key_results.map((result) => (
                        <KeyResultRow key={result.id} result={result} mayWrite={mayWrite} />
                    ))}
                </ul>
            )}
            {objective.measures.length > 0 && (
                <ul
                    aria-label={t('okr.measures', { title: objective.title })}
                    className="flex list-disc flex-col gap-1 pl-5 text-sm"
                >
                    {objective.measures.map((measure) => (
                        <li key={measure.id}>
                            <RefText text={measure.title} />
                            {measure.description !== '' && (
                                <>
                                    : <RefText text={measure.description} />
                                </>
                            )}
                            {mayWrite && (
                                <ActionButton
                                    uiId={`okr.delete-measure:${measure.id}`}
                                    label={t('okr.deleteMeasure', { title: measure.title })}
                                    onPress={() =>
                                        void change(
                                            () => command('DELETE', `/api/okr/measures/${measure.id}`),
                                            ['overview'],
                                            setError,
                                        )
                                    }
                                    className={`${plainButton} ml-2`}
                                >
                                    <Icon name="remove" />
                                </ActionButton>
                            )}
                        </li>
                    ))}
                </ul>
            )}
            {mayWrite && (
                <>
                    <ObjectiveForms objective={objective} />
                    <ActionButton
                        uiId={`okr.delete-objective:${objective.id}`}
                        label={t('okr.deleteObjective', { reference: objective.reference })}
                        onPress={() =>
                            void change(
                                () => command('DELETE', `/api/okr/objectives/${objective.id}`),
                                ['overview'],
                                setError,
                            )
                        }
                        className={`${plainButton} self-start`}
                    />
                    <FieldError id={`okr.delete-error:${objective.id}`} error={error} />
                </>
            )}
        </li>
    );
}

function UnitSection({ unit, units, period }: { unit: UnitOkr; units: UnitOkr[]; period: string }) {
    const [error, setError] = useState<string | null>(null);
    const [title, setTitle] = useState('');
    const [target, setTarget] = useState('');
    const choices = contributionChoices(units, unit);
    const errorId = `okr.unit-error:${unit.id}`;
    const add = (event: FormEvent) => {
        event.preventDefault();
        const sent = title;
        void change(
            () =>
                command('POST', '/api/okr/objectives', {
                    unit_id: unit.id,
                    period,
                    title: sent,
                    contributes_to: target === '' ? null : Number(target),
                }),
            ['overview'],
            setError,
        ).then((done) => done && setTitle(clearSent(sent)));
    };
    const release = () =>
        void change(() => command('POST', '/api/okr/releases', { unit_id: unit.id, period }), ['overview'], setError);
    return (
        <section
            aria-labelledby={`okr-unit-${unit.id}`}
            className="mt-6"
            style={{ marginLeft: `${Math.min(unit.depth, 4)}rem` }}
        >
            <h3 id={`okr-unit-${unit.id}`} className="text-lg font-semibold">
                {unit.name} <span className={muted}>({unit.kind})</span>
            </h3>
            <p className={muted}>{releaseText(unit.release)}</p>
            {unit.release.may_release && (
                <ActionButton
                    uiId={`okr.release:${unit.id}`}
                    label={t('okr.release.submit', { unit: unit.name })}
                    onPress={release}
                    className={`${primaryAction} mt-2 px-3 py-1.5`}
                />
            )}
            {unit.objectives.length === 0 ? (
                <p className={`${muted} mt-2`}>{t('okr.noObjectives')}</p>
            ) : (
                <ul className="mt-2 flex flex-col gap-3">
                    {unit.objectives.map((objective) => (
                        <ObjectiveCard key={objective.id} objective={objective} mayWrite={unit.may_write} />
                    ))}
                </ul>
            )}
            {unit.may_write && (
                <form onSubmit={add} className="mt-3 flex flex-wrap items-end gap-2">
                    <label className="flex flex-col gap-1">
                        <span className="text-sm">{t('okr.objectiveTitle')}</span>
                        <Field
                            uiId={`okr.objective-title:${unit.id}`}
                            label={t('okr.objectiveTitle')}
                            labelled
                            error={error}
                            errorId={errorId}
                            value={title}
                            maxLength={200}
                            onChange={(event) => setTitle(event.target.value)}
                            className={field}
                        />
                    </label>
                    {choices.length > 0 && (
                        <label className="flex flex-col gap-1">
                            <span className="text-sm">{t('okr.contribution')}</span>
                            <Select
                                uiId={`okr.contribution:${unit.id}`}
                                label={t('okr.contribution')}
                                labelled
                                value={target}
                                onChange={(event) => setTarget(event.target.value)}
                                options={[
                                    { value: '', label: t('okr.noContribution') },
                                    ...choices.map((objective) => ({
                                        value: String(objective.id),
                                        label: `${objective.reference} ${objective.title}`,
                                    })),
                                ]}
                                className={field}
                            />
                        </label>
                    )}
                    <ActionButton
                        uiId={`okr.add-objective:${unit.id}`}
                        label={t('okr.addObjective')}
                        type="submit"
                        className={`${primaryAction} px-3 py-1.5`}
                    />
                </form>
            )}
            <FieldError id={errorId} error={error} />
        </section>
    );
}

// Strategy and OKR per unit (issue 98, STR-01, STR-03 to STR-06): objectives, key results, measures, the release.
export default function Index({ overview }: Props) {
    return (
        <Page title={t('okr.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('okr.intro')}</p>
            <nav aria-label={t('okr.periods')} className="mb-2 flex flex-wrap items-center gap-2 text-sm">
                {periodChoices(overview.period).map((choice) => {
                    const current = choice.key === overview.period;
                    return (
                        <ActionLink
                            key={choice.key}
                            uiId={`okr.period:${choice.key}`}
                            label={t('okr.showPeriod', { label: choice.label })}
                            href={`/okr?period=${choice.key}`}
                            aria-current={current ? 'page' : undefined}
                            className={current ? chipOn : chipOff}
                        >
                            {choice.label}
                        </ActionLink>
                    );
                })}
            </nav>
            <h2 className="mt-4 text-xl font-semibold">{overview.label}</h2>
            {overview.units.length === 0 ? (
                <p className="mt-2 max-w-prose">{t('okr.none')}</p>
            ) : (
                overview.units.map((unit) => (
                    <UnitSection key={unit.id} unit={unit} units={overview.units} period={overview.period} />
                ))
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
