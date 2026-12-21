import { router } from '@inertiajs/react';
import { useState } from 'react';

import { command } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, Field, Select } from '../ui/controls';
import { primaryAction } from '../ui/surfaces';
import {
    formOf,
    metaPath,
    requestPath,
    shownValue,
    valuesOf,
    type Choices,
    type MetaField,
    type MetaForm,
    type MetaView,
    type PendingView,
    type StakeholderRow,
    type StakeholderView,
} from './types';

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

function partyName(view: StakeholderView): string {
    if (view.party.name !== null) return view.party.name;
    return view.party.kind === 'person' ? t('catalog.meta.hiddenPerson') : t('catalog.meta.unknownUnit');
}

/** What is stored, as the viewer may see it (issue 338). */
function Values({ meta }: { meta: MetaView }) {
    return (
        <dl className="mb-2 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
            {meta.definition.fields.map((field) => {
                if (field.type === 'stakeholders') {
                    const views = meta.stakeholders.filter((view) => view.field === field.key);
                    return <StakeholderList key={field.key} label={field.label} views={views} />;
                }
                return <ValuePair key={field.key} label={field.label} value={shownValue(field, meta)} />;
            })}
        </dl>
    );
}

function ValuePair({ label, value }: { label: string; value: string | null }) {
    return (
        <>
            <dt>{label}</dt>
            <dd>{value ?? t('catalog.meta.none')}</dd>
        </>
    );
}

function StakeholderList({ label, views }: { label: string; views: StakeholderView[] }) {
    return (
        <>
            <dt>{label}</dt>
            <dd>
                {views.length === 0 ? (
                    t('catalog.meta.none')
                ) : (
                    <ul>
                        {views.map((view, index) => (
                            <li key={index}>{t('catalog.meta.inRole', { name: partyName(view), role: view.role })}</li>
                        ))}
                    </ul>
                )}
            </dd>
        </>
    );
}

function partyOptions(choices: Choices): { value: string; label: string }[] {
    return [
        { value: '', label: t('catalog.meta.choose') },
        ...choices.units.map((unit) => ({
            value: `unit:${unit.id}`,
            label: t('catalog.meta.unit', { name: unit.name }),
        })),
        ...choices.persons.map((person) => ({ value: `person:${person.id}`, label: person.name })),
    ];
}

function Rows({
    field,
    rows,
    choices,
    change,
}: {
    field: MetaField;
    rows: StakeholderRow[];
    choices: Choices;
    change: (rows: StakeholderRow[]) => void;
}) {
    const options = partyOptions(choices);
    const set = (index: number, row: Partial<StakeholderRow>) =>
        change(rows.map((old, at) => (at === index ? { ...old, ...row } : old)));
    return (
        <fieldset className="mb-4">
            <legend className="font-semibold">{field.label}</legend>
            <p className={muted}>{t('catalog.meta.hiddenKept')}</p>
            <ul className="flex flex-col gap-2">
                {rows.map((row, index) => (
                    <li key={index} className="flex flex-wrap items-end gap-2">
                        <label className="block text-sm">
                            {t('catalog.meta.party')}
                            <Select
                                uiId={`catalog.meta.party:${index}`}
                                label={t('catalog.meta.party')}
                                labelled
                                options={options}
                                value={row.party}
                                onChange={(event) => set(index, { party: event.target.value })}
                                className={input}
                            />
                        </label>
                        <label className="block text-sm">
                            {t('catalog.meta.role')}
                            <Field
                                uiId={`catalog.meta.role:${index}`}
                                label={t('catalog.meta.role')}
                                labelled
                                value={row.role}
                                maxLength={500}
                                onChange={(event) => set(index, { role: event.target.value })}
                                className={input}
                            />
                        </label>
                        <ActionButton
                            uiId={`catalog.meta.remove:${index}`}
                            label={t('catalog.meta.removeRow', { index: String(index + 1) })}
                            onPress={() => change(rows.filter((_, at) => at !== index))}
                            className="inline-flex py-1 underline"
                        />
                    </li>
                ))}
            </ul>
            <ActionButton
                uiId={`catalog.meta.add:${field.key}`}
                label={t('catalog.meta.add', { field: field.label })}
                onPress={() => change([...rows, { party: '', role: '' }])}
                className="inline-flex py-1 underline"
            />
        </fieldset>
    );
}

function scalarOptions(field: MetaField, choices: Choices): { value: string; label: string }[] | null {
    if (field.type === 'select' || field.type === 'confidentiality') {
        const options = field.options.map((option) => ({ value: option, label: option }));
        return field.required ? options : [{ value: '', label: t('catalog.meta.none') }, ...options];
    }
    if (field.type === 'org_unit') {
        return [
            { value: '', label: t('catalog.meta.none') },
            ...choices.units.map((unit) => ({ value: String(unit.id), label: unit.name })),
        ];
    }
    return null;
}

function Scalar({
    field,
    value,
    choices,
    change,
}: {
    field: MetaField;
    value: string;
    choices: Choices;
    change: (value: string) => void;
}) {
    const options = scalarOptions(field, choices);
    return (
        <label className="mb-4 block max-w-md text-sm">
            {field.label}
            {options === null ? (
                <Field
                    uiId={`catalog.meta.field:${field.key}`}
                    label={field.label}
                    labelled
                    required={field.required}
                    value={value}
                    maxLength={field.type === 'text' ? (field.max_length ?? 500) : undefined}
                    onChange={(event) => change(event.target.value)}
                    className={input}
                />
            ) : (
                <Select
                    uiId={`catalog.meta.field:${field.key}`}
                    label={field.label}
                    labelled
                    required={field.required}
                    options={options}
                    value={value}
                    onChange={(event) => change(event.target.value)}
                    className={input}
                />
            )}
        </label>
    );
}

/** The form generated from the definition; the server checks everything again. */
function EditForm({ reference, meta, choices }: { reference: string; meta: MetaView; choices: Choices }) {
    const [form, setForm] = useState<MetaForm>(() => formOf(meta));
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function save() {
        setBusy(true);
        setError(null);
        try {
            await command('PUT', metaPath(reference), { values: valuesOf(meta.definition, form) });
            router.reload();
        } catch (failure) {
            setError(t('catalog.meta.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <form
            aria-label={t('catalog.meta.edit')}
            className="mt-4 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
        >
            <h3 className="mb-2 font-semibold">{t('catalog.meta.edit')}</h3>
            {meta.definition.fields.map((field) =>
                field.type === 'stakeholders' ? (
                    <Rows
                        key={field.key}
                        field={field}
                        rows={form.rows[field.key] ?? []}
                        choices={choices}
                        change={(rows) => setForm({ ...form, rows: { ...form.rows, [field.key]: rows } })}
                    />
                ) : (
                    <Scalar
                        key={field.key}
                        field={field}
                        value={form.scalars[field.key] ?? ''}
                        choices={choices}
                        change={(value) => setForm({ ...form, scalars: { ...form.scalars, [field.key]: value } })}
                    />
                ),
            )}
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            <ActionButton
                uiId="catalog.meta.save"
                label={t('catalog.meta.save')}
                type="submit"
                disabledReason={busy ? t('catalog.meta.saving') : null}
                className={`${primaryAction} px-4 py-2`}
            />
        </form>
    );
}

/** A class change from or to V3 that waits for a second person (CLS-01.7). */
function Pending({ reference, pending }: { reference: string; pending: PendingView }) {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function decide(approve: boolean) {
        setBusy(true);
        setError(null);
        try {
            await command(approve ? 'POST' : 'DELETE', requestPath(reference, approve), {});
            router.reload();
        } catch (failure) {
            setError(t('catalog.meta.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    const disabled = busy ? t('catalog.meta.saving') : null;
    return (
        <section
            aria-label={t('catalog.meta.pending')}
            className="mt-4 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
        >
            <h3 className="mb-2 font-semibold">{t('catalog.meta.pending')}</h3>
            <p className={muted}>{t('catalog.meta.pendingIntro')}</p>
            <p>
                {pending.requested_by === null
                    ? t('catalog.meta.pendingByHidden')
                    : t('catalog.meta.pendingBy', { name: pending.requested_by })}
            </p>
            <ul className="mb-2">
                {pending.changes.map((change) => (
                    <li key={change.key}>{t('catalog.meta.pendingChange', change)}</li>
                ))}
            </ul>
            {pending.own && <p className={muted}>{t('catalog.meta.ownRequest')}</p>}
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            <div className="flex flex-wrap items-center gap-2">
                {pending.may_approve && (
                    <ActionButton
                        uiId="catalog.meta.approve"
                        label={t('catalog.meta.approve')}
                        onPress={() => void decide(true)}
                        disabledReason={disabled}
                        className={`${primaryAction} px-4 py-2`}
                    />
                )}
                <ActionButton
                    uiId="catalog.meta.withdraw"
                    label={pending.own ? t('catalog.meta.withdraw') : t('catalog.meta.reject')}
                    onPress={() => void decide(false)}
                    disabledReason={disabled}
                    className="inline-flex py-1 underline"
                />
            </div>
        </section>
    );
}

// The extra information of a catalog entity (issue 338, CAT-04): confidentiality classes, owning team, stakeholders.
export default function Meta({
    reference,
    meta,
    choices,
}: {
    reference: string;
    meta: MetaView;
    choices: Choices | null;
}) {
    return (
        <section aria-label={meta.definition.label}>
            <h2 className="mt-6 mb-2 text-lg font-semibold">{meta.definition.label}</h2>
            <Values meta={meta} />
            {meta.problems.length > 0 && (
                <ul className="mb-2 max-w-prose">
                    {meta.problems.map((problem) => (
                        <li key={problem}>{t('catalog.meta.problem', { problem })}</li>
                    ))}
                </ul>
            )}
            {meta.pending !== null && <Pending reference={reference} pending={meta.pending} />}
            {meta.may_edit && choices !== null && meta.pending === null && (
                <EditForm reference={reference} meta={meta} choices={choices} />
            )}
        </section>
    );
}
