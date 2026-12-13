import { router } from '@inertiajs/react';
import { useState } from 'react';

import { command } from '../http/command';
import { t } from '../i18n';
import { ActionAnchor, ActionButton, Alert, Field, TextArea } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction } from '../ui/surfaces';
import {
    changedFields,
    changePath,
    changeStateLabels,
    fieldLabel,
    formValue,
    suggestionsFor,
    tagsOf,
    type ChangeField,
    type ChangeForm,
    type ChangeView,
    type FormValue,
    type LinkRow,
    type Suggestion,
} from './change';

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const linkClass = 'inline-flex py-1 underline';

function label(field: ChangeField): string {
    const key = fieldLabel(field.path);
    return key === null ? field.path : t(key);
}

/** The changes asked for and their merge requests, newest first (issue 339). */
export function Changes({ changes }: { changes: ChangeView[] }) {
    if (changes.length === 0) return null;
    return (
        <>
            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('catalog.change.list')}</h2>
            <ul aria-label={t('catalog.change.list')} className="flex flex-col gap-2">
                {changes.map((change) => (
                    <li key={change.number} className="flex flex-wrap items-center gap-2">
                        <span>
                            {t('catalog.change.item', {
                                number: String(change.number),
                                state: t(changeStateLabels[change.state]),
                            })}
                        </span>
                        {change.url !== null && (
                            <ActionAnchor
                                uiId={`catalog.change.open:${change.number}`}
                                label={t('catalog.change.open', { number: String(change.number) })}
                                href={change.url}
                                rel="noopener noreferrer"
                                className={linkClass}
                            />
                        )}
                        {change.problem !== null && <span className={muted}>{change.problem}</span>}
                    </li>
                ))}
            </ul>
        </>
    );
}

function Options({ id, suggestions }: { id: string; suggestions: Suggestion[] }) {
    return (
        <datalist id={id}>
            {suggestions.map((suggestion) => (
                <option key={suggestion.ref} value={suggestion.ref}>
                    {suggestion.title}
                </option>
            ))}
        </datalist>
    );
}

function Rows({
    field,
    values,
    listId,
    change,
}: {
    field: ChangeField;
    values: string[];
    listId: string;
    change: (values: string[]) => void;
}) {
    const name = label(field);
    return (
        <fieldset className="mb-4">
            <legend className="font-semibold">{name}</legend>
            <ul className="flex flex-col gap-2">
                {values.map((value, index) => (
                    <li key={index} className="flex flex-wrap items-end gap-2">
                        <Field
                            uiId={`catalog.change.entry:${uiKey(`${field.path} ${index}`)}`}
                            label={t('catalog.change.entry', { field: name, index: String(index + 1) })}
                            value={value}
                            list={listId}
                            maxLength={200}
                            onChange={(event) =>
                                change(values.map((old, at) => (at === index ? event.target.value : old)))
                            }
                            className={input}
                        />
                        <ActionButton
                            uiId={`catalog.change.remove:${uiKey(`${field.path} ${index}`)}`}
                            label={t('catalog.change.remove', { field: name, index: String(index + 1) })}
                            onPress={() => change(values.filter((_, at) => at !== index))}
                            className={linkClass}
                        />
                    </li>
                ))}
            </ul>
            <ActionButton
                uiId={`catalog.change.add:${uiKey(field.path)}`}
                label={t('catalog.change.add', { field: name })}
                onPress={() => change([...values, ''])}
                className={linkClass}
            />
        </fieldset>
    );
}

function Links({ field, rows, change }: { field: ChangeField; rows: LinkRow[]; change: (rows: LinkRow[]) => void }) {
    const name = label(field);
    const set = (index: number, row: Partial<LinkRow>) =>
        change(rows.map((old, at) => (at === index ? { ...old, ...row } : old)));
    return (
        <fieldset className="mb-4">
            <legend className="font-semibold">{name}</legend>
            <ul className="flex flex-col gap-2">
                {rows.map((row, index) => (
                    <li key={index} className="flex flex-wrap items-end gap-2">
                        <Field
                            uiId={`catalog.change.link-url:${index}`}
                            label={t('catalog.change.linkUrl', { index: String(index + 1) })}
                            type="url"
                            value={row.url}
                            maxLength={200}
                            onChange={(event) => set(index, { url: event.target.value })}
                            className={input}
                        />
                        <Field
                            uiId={`catalog.change.link-title:${index}`}
                            label={t('catalog.change.linkTitle', { index: String(index + 1) })}
                            value={row.title}
                            maxLength={200}
                            onChange={(event) => set(index, { title: event.target.value })}
                            className={input}
                        />
                        <ActionButton
                            uiId={`catalog.change.remove:${uiKey(`${field.path} ${index}`)}`}
                            label={t('catalog.change.remove', { field: name, index: String(index + 1) })}
                            onPress={() => change(rows.filter((_, at) => at !== index))}
                            className={linkClass}
                        />
                    </li>
                ))}
            </ul>
            <ActionButton
                uiId={`catalog.change.add:${uiKey(field.path)}`}
                label={t('catalog.change.add', { field: name })}
                onPress={() => change([...rows, { url: '', title: '' }])}
                className={linkClass}
            />
        </fieldset>
    );
}

function Single({
    field,
    value,
    listId,
    change,
}: {
    field: ChangeField;
    value: string;
    listId: string | undefined;
    change: (value: string) => void;
}) {
    const name = label(field);
    const uiId = `catalog.change.field:${uiKey(field.path)}`;
    return (
        <label className="mb-4 block max-w-md text-sm">
            {name}
            {field.shape === 'long_text' ? (
                <TextArea
                    uiId={uiId}
                    label={name}
                    labelled
                    value={value}
                    maxLength={4000}
                    rows={4}
                    onChange={(event) => change(event.target.value)}
                    className={input}
                />
            ) : (
                <Field
                    uiId={uiId}
                    label={name}
                    labelled
                    required={field.required}
                    value={value}
                    list={listId}
                    maxLength={200}
                    onChange={(event) => change(event.target.value)}
                    className={input}
                />
            )}
        </label>
    );
}

function Input({
    field,
    value,
    suggestions,
    change,
}: {
    field: ChangeField;
    value: FormValue;
    suggestions: Suggestion[];
    change: (value: FormValue) => void;
}) {
    const listId = `catalog-change-${field.path.replace('.', '-')}`;
    const offered = suggestionsFor(field, suggestions);
    const list = offered.length > 0 ? <Options id={listId} suggestions={offered} /> : null;
    if (field.shape === 'refs') {
        return (
            <>
                <Rows field={field} values={value as string[]} listId={listId} change={change} />
                {list}
            </>
        );
    }
    if (field.shape === 'links') return <Links field={field} rows={value as LinkRow[]} change={change} />;
    if (field.shape === 'tags') {
        return (
            <Single
                field={field}
                value={(value as string[]).join(', ')}
                listId={undefined}
                change={(text) => change(tagsOf(text))}
            />
        );
    }
    return (
        <>
            <Single field={field} value={value as string} listId={list === null ? undefined : listId} change={change} />
            {list}
        </>
    );
}

/** The form that asks for a merge request with the changed catalog-info.yaml (issue 339, CAT-03). */
export function ChangeEditor({ reference, form }: { reference: string; form: ChangeForm }) {
    const initial = () => Object.fromEntries(form.fields.map((field) => [field.path, formValue(field)]));
    const [values, setValues] = useState<Record<string, FormValue>>(initial);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function send() {
        setBusy(true);
        setError(null);
        try {
            await command('POST', changePath(reference), { fields: changedFields(form.fields, values) });
            router.reload();
        } catch (failure) {
            setError(t('catalog.change.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <form
            aria-label={t('catalog.change.title')}
            className="mt-6 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
            onSubmit={(event) => {
                event.preventDefault();
                void send();
            }}
        >
            <h2 className="mb-2 text-lg font-semibold">{t('catalog.change.title')}</h2>
            <p className={`${muted} mb-4 max-w-prose`}>{t('catalog.change.intro')}</p>
            {form.fields.map((field) => (
                <Input
                    key={field.path}
                    field={field}
                    value={values[field.path] ?? formValue(field)}
                    suggestions={form.suggestions}
                    change={(value) => setValues({ ...values, [field.path]: value })}
                />
            ))}
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            <ActionButton
                uiId="catalog.change.send"
                label={t('catalog.change.send')}
                type="submit"
                disabledReason={busy ? t('catalog.change.sending') : null}
                className={`${primaryAction} px-4 py-2`}
            />
        </form>
    );
}
