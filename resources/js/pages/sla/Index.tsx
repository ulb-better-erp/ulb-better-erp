import { router } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { EMPTY, apiPath, formOf, payloadOf, type Category, type DaySet, type Form } from '../../sla/form';
import { ActionButton, Alert, Field, Select, TextArea } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    categories: Category[];
    workflows: { id: number; name: string }[];
    may_manage: boolean;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const secondary = 'rounded-md border border-zinc-400 px-4 py-2 dark:border-zinc-500';

/** The form of a new or a changed category; the server checks everything again. */
function CategoryForm({
    workflows,
    editing,
    done,
}: {
    workflows: Props['workflows'];
    editing: Category | null;
    done: () => void;
}) {
    const [form, setForm] = useState<Form>(editing === null ? EMPTY : formOf(editing));
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const change = (patch: Partial<Form>) => setForm((current) => ({ ...current, ...patch }));
    const title = editing === null ? t('sla.new') : t('sla.edit', { name: editing.name });

    async function save() {
        const payload = payloadOf(form);
        if ('problem' in payload) {
            setError(t(`sla.problem.${payload.problem}`, { entry: payload.detail ?? '' }));
            return;
        }
        setBusy(true);
        setError(null);
        try {
            await command(editing === null ? 'POST' : 'PUT', apiPath(editing?.id), payload.body);
            done();
            router.reload();
        } catch (failure) {
            setError(t('sla.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <form
            aria-label={title}
            className="mt-6 max-w-md rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
        >
            <h2 className="mb-2 font-semibold">{title}</h2>
            <label className="mb-4 block text-sm">
                {t('sla.name')}
                <Field
                    uiId="sla.form.name"
                    label={t('sla.name')}
                    labelled
                    required
                    maxLength={80}
                    value={form.name}
                    onChange={(event) => change({ name: event.target.value })}
                    className={input}
                />
            </label>
            <label className="mb-4 block text-sm">
                {t('sla.workflow')}
                <Select
                    uiId="sla.form.workflow"
                    label={t('sla.workflow')}
                    labelled
                    options={[
                        { value: '', label: t('sla.defaultWorkflow') },
                        ...workflows.map((workflow) => ({ value: String(workflow.id), label: workflow.name })),
                    ]}
                    value={form.workflow}
                    onChange={(event) => change({ workflow: event.target.value })}
                    className={input}
                />
            </label>
            <label className="mb-4 block text-sm">
                {t('sla.hours')}
                <Field
                    uiId="sla.form.hours"
                    label={t('sla.hours')}
                    labelled
                    required
                    inputMode="decimal"
                    value={form.hours}
                    onChange={(event) => change({ hours: event.target.value })}
                    className={input}
                />
            </label>
            <label className="mb-4 block text-sm">
                {t('sla.clock')}
                <Select
                    uiId="sla.form.clock"
                    label={t('sla.clock')}
                    labelled
                    options={[
                        { value: 'service_hours', label: t('sla.serviceHours') },
                        { value: 'always', label: t('sla.always') },
                    ]}
                    value={form.clock}
                    onChange={(event) => change({ clock: event.target.value as Form['clock'] })}
                    className={input}
                />
            </label>
            {form.clock === 'service_hours' && (
                <>
                    <label className="mb-4 block text-sm">
                        {t('sla.days')}
                        <Select
                            uiId="sla.form.days"
                            label={t('sla.days')}
                            labelled
                            options={(['weekdays', 'six', 'all'] as DaySet[]).map((set) => ({
                                value: set,
                                label: t(`sla.daySets.${set}`),
                            }))}
                            value={form.days}
                            onChange={(event) => change({ days: event.target.value as DaySet })}
                            className={input}
                        />
                    </label>
                    <label className="mb-4 block text-sm">
                        {t('sla.from')}
                        <Field
                            uiId="sla.form.from"
                            label={t('sla.from')}
                            labelled
                            required
                            value={form.from}
                            onChange={(event) => change({ from: event.target.value })}
                            className={input}
                        />
                    </label>
                    <label className="mb-4 block text-sm">
                        {t('sla.to')}
                        <Field
                            uiId="sla.form.to"
                            label={t('sla.to')}
                            labelled
                            required
                            value={form.to}
                            onChange={(event) => change({ to: event.target.value })}
                            className={input}
                        />
                    </label>
                    <label className="mb-4 block text-sm">
                        {t('sla.holidays')}
                        <TextArea
                            uiId="sla.form.holidays"
                            label={t('sla.holidays')}
                            labelled
                            rows={3}
                            value={form.holidays}
                            onChange={(event) => change({ holidays: event.target.value })}
                            className={input}
                        />
                    </label>
                </>
            )}
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            <div className="flex flex-wrap gap-3">
                <ActionButton
                    uiId="sla.form.save"
                    label={t('sla.save')}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={`${primaryAction} px-4 py-2`}
                />
                {editing !== null && (
                    <ActionButton uiId="sla.form.cancel" label={t('sla.cancel')} onPress={done} className={secondary} />
                )}
            </div>
        </form>
    );
}

// The central catalog of request categories (issue 47, TKT-07, TKT-08): every category with its flow and SLA;
// holders of the catalog's role add, change and remove them.
export default function Index({ categories, workflows, may_manage }: Props) {
    const [editing, setEditing] = useState<Category | null>(null);
    const [error, setError] = useState<string | null>(null);

    async function remove(category: Category) {
        setError(null);
        try {
            await command('DELETE', apiPath(category.id));
            router.reload();
        } catch (failure) {
            setError(t('sla.failed', { message: (failure as Error).message }));
        }
    }

    return (
        <Page title={t('sla.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('sla.intro')}</p>
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            {categories.length === 0 ? (
                <p>{t('sla.empty')}</p>
            ) : (
                <ul aria-label={t('sla.list')} className="flex flex-col gap-2">
                    {categories.map((category) => (
                        <li
                            key={category.id}
                            className="flex flex-col gap-1 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
                        >
                            <h2 className="font-semibold">{category.name}</h2>
                            <span className={muted}>
                                {t('sla.flow', { workflow: category.workflow ?? t('sla.defaultWorkflow') })}
                            </span>
                            <span className={muted}>{t('sla.deadline', { sla: category.sla_text })}</span>
                            {may_manage && (
                                <div className="flex flex-wrap gap-3">
                                    <ActionButton
                                        uiId={`sla.edit:${category.id}`}
                                        label={t('sla.editOne', { name: category.name })}
                                        onPress={() => setEditing(category)}
                                        className={secondary}
                                    >
                                        {t('sla.change')}
                                    </ActionButton>
                                    <ActionButton
                                        uiId={`sla.remove:${category.id}`}
                                        label={t('sla.removeOne', { name: category.name })}
                                        onPress={() => void remove(category)}
                                        className={secondary}
                                    >
                                        {t('sla.remove')}
                                    </ActionButton>
                                </div>
                            )}
                        </li>
                    ))}
                </ul>
            )}
            {may_manage && (
                <CategoryForm
                    key={editing?.id ?? 'new'}
                    workflows={workflows}
                    editing={editing}
                    done={() => setEditing(null)}
                />
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
