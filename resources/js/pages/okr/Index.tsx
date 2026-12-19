import { type FormEvent, type ReactNode, useState } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import {
    checkInText,
    contributionChoices,
    itemIds,
    itemsText,
    keyResultText,
    releaseText,
    type KeyResult,
    type Measure,
    type Objective,
    type Overview,
    type Quarter,
    type UnitOkr,
} from '../../okr/types';
import Views from '../../okr/Views';
import RefText from '../../references/RefText';
import Icon from '../../ui/Icon';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, Field, FieldError, Select } from '../../ui/controls';
import { clearSent } from '../../ui/fields';
import { primaryAction } from '../../ui/surfaces';
import { change } from '../../work-items/Panels';

interface Props {
    overview: Overview;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const field = 'rounded-md border border-zinc-300 bg-white px-2 py-1 dark:border-zinc-700 dark:bg-zinc-900';
const plainButton = 'rounded-md border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600';

/** One key result with its progress and its latest check-in; the team checks in, a writer may delete it. */
function KeyResultRow({ result, mayWrite, mayCheckIn }: { result: KeyResult; mayWrite: boolean; mayCheckIn: boolean }) {
    const [current, setCurrent] = useState(result.current === null ? '' : String(result.current));
    const [note, setNote] = useState('');
    const [error, setError] = useState<string | null>(null);
    const errorId = `okr.result-error:${result.id}`;
    const save = () => {
        const sent = note;
        void change(
            () =>
                command('POST', `/api/okr/key-results/${result.id}/check-ins`, {
                    value: Number(current.replace(',', '.')),
                    note: sent,
                }),
            ['overview'],
            setError,
        ).then((done) => done && setNote(clearSent(sent)));
    };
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
            <span className={muted}>{checkInText(result)}</span>
            {(mayCheckIn || mayWrite) && (
                <div className="flex flex-wrap items-end gap-2">
                    {mayCheckIn && (
                        <>
                            <Field
                                uiId={`okr.current:${result.id}`}
                                label={t('okr.current', { title: result.title })}
                                error={error}
                                errorId={errorId}
                                inputMode="decimal"
                                value={current}
                                onChange={(event) => setCurrent(event.target.value)}
                                className={`${field} w-24`}
                            />
                            <Field
                                uiId={`okr.note:${result.id}`}
                                label={t('okr.note', { title: result.title })}
                                placeholder={t('okr.checkInNote')}
                                value={note}
                                maxLength={1000}
                                onChange={(event) => setNote(event.target.value)}
                                className={field}
                            />
                            <ActionButton
                                uiId={`okr.check-in:${result.id}`}
                                label={t('okr.checkIn')}
                                onPress={save}
                                className={plainButton}
                            />
                        </>
                    )}
                    {mayWrite && (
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
                    )}
                    <FieldError id={errorId} error={error} className="w-full" />
                </div>
            )}
        </li>
    );
}

/** A measure with its quarter and its work items as numbers; a writer sets the work items by their IDs. */
function MeasureRow({ measure, mayWrite, quarters }: { measure: Measure; mayWrite: boolean; quarters: Quarter[] }) {
    const [error, setError] = useState<string | null>(null);
    const [items, setItems] = useState('');
    const errorId = `okr.measure-error:${measure.id}`;
    const quarter = quarters.find((candidate) => candidate.key === measure.quarter);
    return (
        <li className="flex flex-col gap-1">
            <span>
                <RefText text={measure.title} />
                {measure.description !== '' && (
                    <>
                        : <RefText text={measure.description} />
                    </>
                )}
            </span>
            <span className={muted}>
                {quarter === undefined ? t('okr.unplanned') : quarter.label} · {itemsText(measure.items)}
            </span>
            {mayWrite && (
                <div className="flex flex-wrap items-end gap-2">
                    <Field
                        uiId={`okr.items:${measure.id}`}
                        label={t('okr.items.field', { title: measure.title })}
                        placeholder={t('okr.items.example')}
                        error={error}
                        errorId={errorId}
                        value={items}
                        onChange={(event) => setItems(event.target.value)}
                        className={field}
                    />
                    <ActionButton
                        uiId={`okr.save-items:${measure.id}`}
                        label={t('okr.items.save')}
                        onPress={() =>
                            void change(
                                () =>
                                    command('PUT', `/api/okr/measures/${measure.id}/items`, {
                                        items: itemIds(items),
                                    }),
                                ['overview'],
                                setError,
                            )
                        }
                        className={plainButton}
                    />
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
function ObjectiveForms({ objective, quarters }: { objective: Objective; quarters: Quarter[] }) {
    const [error, setError] = useState<string | null>(null);
    const [title, setTitle] = useState('');
    const [unit, setUnit] = useState('');
    const [baseline, setBaseline] = useState('');
    const [target, setTarget] = useState('');
    const [measure, setMeasure] = useState('');
    const [quarter, setQuarter] = useState('');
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
            () => command('POST', `/api/okr/objectives/${objective.id}/measures`, { title: sent, quarter }),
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
                <label className="flex flex-col gap-1">
                    <span className="text-sm">{t('okr.quarter')}</span>
                    <Select
                        uiId={`okr.measure-quarter:${objective.id}`}
                        label={t('okr.quarter')}
                        labelled
                        value={quarter}
                        onChange={(event) => setQuarter(event.target.value)}
                        options={[
                            { value: '', label: t('okr.unplanned') },
                            ...quarters.map((choice) => ({ value: choice.key, label: choice.label })),
                        ]}
                        className={field}
                    />
                </label>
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

function ObjectiveCard({ objective, unit, quarters }: { objective: Objective; unit: UnitOkr; quarters: Quarter[] }) {
    const mayWrite = unit.may_write;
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
                        <KeyResultRow
                            key={result.id}
                            result={result}
                            mayWrite={mayWrite}
                            mayCheckIn={unit.may_check_in}
                        />
                    ))}
                </ul>
            )}
            {objective.measures.length > 0 && (
                <ul
                    aria-label={t('okr.measures', { title: objective.title })}
                    className="flex list-disc flex-col gap-2 pl-5 text-sm"
                >
                    {objective.measures.map((measure) => (
                        <MeasureRow key={measure.id} measure={measure} mayWrite={mayWrite} quarters={quarters} />
                    ))}
                </ul>
            )}
            {mayWrite && (
                <>
                    <ObjectiveForms objective={objective} quarters={quarters} />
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

function UnitSection({
    unit,
    units,
    period,
    quarters,
}: {
    unit: UnitOkr;
    units: UnitOkr[];
    period: string;
    quarters: Quarter[];
}) {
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
                        <ObjectiveCard key={objective.id} objective={objective} unit={unit} quarters={quarters} />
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

// Strategy and OKR per unit (issues 98 and 99, STR-01, STR-03 to STR-06, STR-08 to STR-10): objectives, key
// results with the team's check-ins, measures with their quarter and work items as numbers, the release.
export default function Index({ overview }: Props) {
    return (
        <Page title={t('okr.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('okr.intro')}</p>
            <Views view="objectives" period={overview.period} />
            <h2 className="mt-4 text-xl font-semibold">{overview.label}</h2>
            {overview.units.length === 0 ? (
                <p className="mt-2 max-w-prose">{t('okr.none')}</p>
            ) : (
                overview.units.map((unit) => (
                    <UnitSection
                        key={unit.id}
                        unit={unit}
                        units={overview.units}
                        period={overview.period}
                        quarters={overview.quarters}
                    />
                ))
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
