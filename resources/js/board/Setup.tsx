import { useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, Field, Select } from '../ui/controls';
import { uiKey } from '../ui/registry';
import {
    type DefinitionInfo,
    type FieldValue,
    type Form,
    definitionOf,
    definitionPath,
    formOf,
    toggled,
} from './definition';

const NONE = '__none__';
const valueKey = (key: string | null) => uiKey(key ?? NONE);

// Setting up a board (#219, BRF-01, BRF-03): where its columns come from (up to three fields, every value
// or a chosen subset) and one filter condition. Saving makes a new version of the definition.
export default function Setup({ space, onSaved }: { space: number; onSaved: () => void }) {
    const [info, setInfo] = useState<DefinitionInfo | null>(null);
    const [form, setForm] = useState<Form | null>(null);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        command('GET', definitionPath(space))
            .then((answer) => {
                const loaded = answer as DefinitionInfo;
                setInfo(loaded);
                setForm(formOf(loaded.definition));
            })
            .catch((failure: unknown) => setError(failure instanceof Error ? failure.message : String(failure)));
    }, [space]);

    if (info === null || form === null)
        return error === null ? <p>{t('board.setup.loading')}</p> : <Alert>{error}</Alert>;

    const valuesOf = (key: string): FieldValue[] => info.fields.find((field) => field.key === key)?.values ?? [];
    const fieldOptions = [
        { value: '', label: t('board.setup.noField') },
        ...info.fields.map((field) => ({ value: field.key, label: field.label })),
    ];
    const setField = (index: number, value: string) => {
        const fields = [...form.fields];
        fields[index] = value;
        setForm({ ...form, fields: fields.filter((field) => field !== ''), subset: [] });
    };
    const single = form.fields.length === 1 ? form.fields[0] : null;

    const save = async () => {
        setError(null);
        try {
            await command('PUT', definitionPath(space), definitionOf(form, info.definition));
            onSaved();
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
    };

    return (
        <section
            aria-labelledby="board-setup"
            className="mb-4 flex flex-col gap-3 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
        >
            <h2 id="board-setup" className="font-semibold">
                {t('board.setup.title', { version: String(info.version) })}
            </h2>
            {error !== null && <Alert>{error}</Alert>}
            <div className="flex flex-wrap gap-3">
                {[0, 1, 2].map((index) =>
                    index > form.fields.length ? null : (
                        <label key={index} className="flex flex-col gap-1 text-sm">
                            {index === 0 ? t('board.setup.columnsFrom') : t('board.setup.andField')}
                            <Select
                                uiId={`board.axisField:${index}`}
                                label={index === 0 ? t('board.setup.columnsFrom') : t('board.setup.andField')}
                                labelled
                                options={fieldOptions}
                                value={form.fields[index] ?? ''}
                                onChange={(event) => setField(index, event.target.value)}
                                className="rounded border border-zinc-400 px-2 py-1 dark:bg-zinc-900"
                            />
                        </label>
                    ),
                )}
            </div>
            {form.fields.length > 0 && (
                <fieldset className="flex flex-col gap-1 text-sm">
                    <legend className="font-medium">{t('board.setup.mode')}</legend>
                    {(['all', 'manual'] as const).map((mode) => (
                        <label key={mode} className="flex items-center gap-2">
                            <Field
                                uiId={`board.axisMode:${mode}`}
                                label={t(`board.setup.${mode}`)}
                                labelled
                                type="radio"
                                name="board-axis-mode"
                                checked={form.mode === mode}
                                onChange={() => setForm({ ...form, mode })}
                            />
                            {t(`board.setup.${mode}`)}
                        </label>
                    ))}
                </fieldset>
            )}
            {single !== null && form.mode === 'manual' && (
                <fieldset className="flex flex-wrap gap-3 text-sm">
                    <legend className="font-medium">{t('board.setup.subset')}</legend>
                    {valuesOf(single).map((value) => (
                        <label key={value.key ?? NONE} className="flex items-center gap-2">
                            <Field
                                uiId={`board.subset:${valueKey(value.key)}`}
                                label={value.label}
                                labelled
                                type="checkbox"
                                checked={form.subset.includes(value.key)}
                                onChange={() =>
                                    setForm({ ...form, subset: toggled(form.subset, value.key, valuesOf(single)) })
                                }
                            />
                            {value.label}
                        </label>
                    ))}
                </fieldset>
            )}
            {form.fields.length > 1 && form.mode === 'manual' && (
                <p className="text-sm">{t('board.setup.tupleSubset')}</p>
            )}
            <label className="flex flex-col gap-1 text-sm">
                {t('board.setup.filter')}
                <Select
                    uiId="board.filterField"
                    label={t('board.setup.filter')}
                    labelled
                    options={fieldOptions}
                    value={form.filterField}
                    onChange={(event) => setForm({ ...form, filterField: event.target.value, filterValues: [] })}
                    className="self-start rounded border border-zinc-400 px-2 py-1 dark:bg-zinc-900"
                />
            </label>
            {form.filterField !== '' && (
                <fieldset className="flex flex-wrap gap-3 text-sm">
                    <legend className="font-medium">{t('board.setup.filterValues')}</legend>
                    {valuesOf(form.filterField).map((value) => (
                        <label key={value.key ?? NONE} className="flex items-center gap-2">
                            <Field
                                uiId={`board.filterValue:${valueKey(value.key)}`}
                                label={value.label}
                                labelled
                                type="checkbox"
                                checked={form.filterValues.includes(value.key)}
                                onChange={() =>
                                    setForm({
                                        ...form,
                                        filterValues: toggled(form.filterValues, value.key, valuesOf(form.filterField)),
                                    })
                                }
                            />
                            {value.label}
                        </label>
                    ))}
                </fieldset>
            )}
            <ActionButton
                uiId="board.saveDefinition"
                label={t('board.setup.save')}
                onPress={() => void save()}
                className="self-start rounded-md border border-zinc-400 px-3 py-1 hover:bg-zinc-100 dark:hover:bg-zinc-800"
            />
        </section>
    );
}
