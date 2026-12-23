import { router } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';

import Panel from '../../approvals/Panel';
import { command } from '../../http/command';
import { t } from '../../i18n';
import {
    apiPath,
    figure,
    formValue,
    healthPath,
    isList,
    sections,
    shown,
    valuesOf,
    rowsFor,
    stepPath,
    targetText,
    type DataSet,
    type DataSetField,
    type Detail,
    type FormValue,
    type Health,
} from '../../services/types';
import Feedback from '../../services/Feedback';
import Lifecycle from '../../services/Lifecycle';
import Parties from '../../services/Parties';
import Project from '../../services/Project';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, Alert, Select, TextArea } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    service: Detail;
    fields: DataSet;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** The record by the data set's sections, as the API sends it. */
function Record({ service, fields }: Props) {
    return (
        <>
            {sections(fields.fields).map(({ section, fields: inSection }) => (
                <section key={section} aria-label={section}>
                    <h2 className="mt-6 mb-2 text-lg font-semibold">{section}</h2>
                    <dl className="mb-2 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
                        {inSection
                            .filter((field) => field.key in service.record)
                            .map((field) => (
                                <div key={field.key} className="contents">
                                    <dt>{field.label}</dt>
                                    <dd>{shown(service.record[field.key]) ?? t('services.none')}</dd>
                                </div>
                            ))}
                    </dl>
                </section>
            ))}
        </>
    );
}

/** What the next decision point still needs (issue 292). */
function Gaps({ service }: { service: Detail }) {
    if (service.next_point === null) return null;
    if (service.missing.length === 0) {
        return <p className="mb-4">{t('services.ready', { point: String(service.next_point) })}</p>;
    }
    return (
        <section aria-label={t('services.gaps', { point: String(service.next_point) })} className="mb-4">
            <p>{t('services.gaps', { point: String(service.next_point) })}</p>
            <ul className="list-disc pl-5">
                {service.missing.map((gap) => (
                    <li key={gap.key}>{t('services.gap', { element: gap.element, label: gap.label })}</li>
                ))}
            </ul>
        </section>
    );
}

/**
 * The decision point (issue 91, SVC-03, SVC-04): a filled draft in work is marked ready; a ready one waits for its
 * approvals (the panel beside it) or goes back to work. The last approval moves it to the next phase on the server.
 */
function Decision({ service }: { service: Detail }) {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    if (service.next_point === null) return null;
    const point = String(service.next_point);

    async function move(step: 'ready' | 'rework') {
        setBusy(true);
        setError(null);
        try {
            await command('POST', stepPath(service.id, step));
            router.reload();
        } catch (failure) {
            setError(t('services.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    const ready = service.step === 'ready';
    return (
        <section aria-label={t('services.decision', { point })} className="mb-4 flex flex-col gap-3">
            <p>{t(ready ? 'services.waiting' : 'services.inWork', { point })}</p>
            {error !== null && <Alert>{error}</Alert>}
            {service.may_edit && !ready && service.missing.length === 0 && (
                <ActionButton
                    uiId="services.ready"
                    label={t('services.markReady', { point })}
                    disabledReason={busy ? t('ui.busy') : null}
                    onPress={() => void move('ready')}
                    className={`${primaryAction} self-start px-4 py-2`}
                />
            )}
            {service.may_edit && ready && (
                <ActionButton
                    uiId="services.rework"
                    label={t('services.rework')}
                    disabledReason={busy ? t('ui.busy') : null}
                    onPress={() => void move('rework')}
                    className="self-start rounded-md border border-zinc-400 px-4 py-2 dark:border-zinc-500"
                />
            )}
            {ready && <Panel artifact={service.service_id} />}
        </section>
    );
}

/**
 * Health metrics (issue 93, SVC-11): only for roles with the key, and loaded only when someone asks to show them,
 * so they reach a shared screen on purpose only. Every rating is written out, never only a colour.
 */
function HealthPanel({ service }: { service: Detail }) {
    const [health, setHealth] = useState<Health | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function toggle() {
        if (health !== null) {
            setHealth(null);
            return;
        }
        setBusy(true);
        setError(null);
        try {
            setHealth((await command('GET', healthPath(service.id))) as Health);
        } catch (failure) {
            setError(t('services.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <section aria-label={t('services.health')} className="mb-4">
            <ActionButton
                uiId="services.health"
                label={t(health === null ? 'services.healthShow' : 'services.healthHide')}
                expanded={health !== null}
                disabledReason={busy ? t('ui.busy') : null}
                onPress={() => void toggle()}
                className="rounded-md border border-zinc-400 px-4 py-2 dark:border-zinc-500"
            />
            {error !== null && <Alert>{error}</Alert>}
            {health !== null &&
                (health.indicators.length === 0 ? (
                    <p className="mt-2">{t('services.healthNone')}</p>
                ) : (
                    <dl className="mt-2 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
                        {health.indicators.map((indicator) => (
                            <div key={indicator.key} className="contents">
                                <dt>{indicator.label}</dt>
                                <dd>
                                    {[
                                        figure(indicator.value, indicator.unit),
                                        targetText(indicator),
                                        indicator.rating_label,
                                    ]
                                        .filter((part) => part !== null)
                                        .join(' · ')}
                                </dd>
                            </div>
                        ))}
                    </dl>
                ))}
        </section>
    );
}

function Control({
    field,
    value,
    change,
}: {
    field: DataSetField;
    value: FormValue;
    change: (value: FormValue) => void;
}) {
    const uiId = `services.field:${field.key}`;
    const max = field.max_length ?? undefined;
    if (field.type === 'closed_list' && field.multiple !== true) {
        const options = (field.options ?? []).map((option) => ({ value: option, label: option }));
        return (
            <Select
                uiId={uiId}
                label={field.label}
                labelled
                options={[{ value: '', label: t('services.none') }, ...options]}
                value={typeof value === 'string' ? value : ''}
                onChange={(event) => change(event.target.value)}
                className={input}
            />
        );
    }
    if (isList(field)) {
        const text = Array.isArray(value) ? value.join(', ') : value;
        return (
            <TextArea
                uiId={uiId}
                label={field.label}
                labelled
                rows={rowsFor(text, 1)}
                value={text}
                onChange={(event) => change(event.target.value)}
                className={input}
            />
        );
    }
    // Text grows with its content, so no value is cut off, also with wider text spacing (DS-A11Y-08).
    const text = typeof value === 'string' ? value : '';
    const lines = field.type === 'long_text' ? 4 : 1;
    return (
        <TextArea
            uiId={uiId}
            label={field.label}
            labelled
            rows={rowsFor(text, lines)}
            maxLength={max}
            value={text}
            onChange={(event) =>
                change(field.type === 'long_text' ? event.target.value : event.target.value.replace(/\s*\n\s*/g, ' '))
            }
            className={input}
        />
    );
}

/** The form generated from the field table; the server checks everything again. */
function EditForm({ service, fields }: Props) {
    const editable = fields.fields.filter((field) => field.type !== 'auto');
    const [form, setForm] = useState<Record<string, FormValue>>(() =>
        Object.fromEntries(editable.map((field) => [field.key, formValue(field, service.record[field.key])])),
    );
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function save() {
        setBusy(true);
        setError(null);
        try {
            await command('PUT', apiPath(service.id), { values: valuesOf(editable, form) });
            router.reload();
        } catch (failure) {
            setError(t('services.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <form
            aria-label={t('services.edit')}
            className="mt-6 max-w-md rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
        >
            <h2 className="mb-2 font-semibold">{t('services.edit')}</h2>
            {editable.map((field) => (
                <label key={field.key} className="mb-4 block text-sm">
                    {field.label}
                    <Control
                        field={field}
                        value={form[field.key] ?? ''}
                        change={(value) => setForm({ ...form, [field.key]: value })}
                    />
                    <span className={muted}>{field.help}</span>
                </label>
            ))}
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            <ActionButton
                uiId="services.save"
                label={t('services.save')}
                type="submit"
                disabledReason={busy ? t('services.saving') : null}
                className={`${primaryAction} px-4 py-2`}
            />
        </form>
    );
}

// One service (issue 92, SVC-02, SVC-08): its core data set in German, the gaps of the next decision point, the form.
export default function Show({ service, fields }: Props) {
    return (
        <Page title={service.name}>
            <p className={`${muted} mb-4`}>
                {t('services.headline', {
                    code: service.service_id,
                    segment: service.segment_label,
                    phase: service.phase_label,
                    status: service.status,
                    unit: service.owner_unit,
                })}
            </p>
            <Lifecycle serviceId={service.id} phase={service.phase} />
            <Parties serviceId={service.id} />
            <Project serviceId={service.id} phase={service.phase} />
            <Feedback serviceId={service.id} />
            <Gaps service={service} />
            <Decision service={service} />
            {service.may_see_health && <HealthPanel service={service} />}
            <Record service={service} fields={fields} />
            {service.may_edit && <EditForm service={service} fields={fields} />}
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
