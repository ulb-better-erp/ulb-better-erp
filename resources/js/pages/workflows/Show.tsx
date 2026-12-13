import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert, TextArea } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';
import {
    call,
    categoryLabel,
    definitionText,
    documentPath,
    rowsFor,
    fromLabel,
    parseDefinition,
    rulesOf,
    stateLabel,
    textOf,
    versionsPath,
    type Definition,
} from '../../workflows/api';

interface Props {
    workflow: {
        id: number;
        key: string;
        name: string;
        version: number;
        latest: number;
        definition: Definition;
        versions: { version: number; created_at: string }[];
        bound_to: string[];
    };
    documents: { artifact: string; state: string }[];
    can_manage: boolean;
    vocabulary: {
        permissions: string[];
        conditions: { key: string; description: string }[];
        hooks: { key: string; description: string }[];
        max_label: number;
    };
}

// One workflow (issue 38, WF-01): its states and transitions, its versions, and the editor whose save is a
// new version.
export default function Show({ workflow, documents, can_manage, vocabulary }: Props) {
    const { definition } = workflow;
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    async function save(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const parsed = parseDefinition(textOf(new FormData(event.currentTarget), 'definition'));
        if (!parsed.ok) {
            setError(t('workflows.notJson', { message: parsed.message }));
            return;
        }
        setBusy(true);
        setError(null);
        try {
            await call('POST', versionsPath(workflow.id), { definition: parsed.value });
            router.visit(`/workflows/${workflow.id}`);
        } catch (failure) {
            setError(t('workflows.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    const hooks = vocabulary.hooks.map((hook) => hook.key).join(', ');
    const conditions = vocabulary.conditions.map((condition) => condition.key).join(', ');
    return (
        <Page title={workflow.name}>
            <p className="mb-4 text-sm text-zinc-600 dark:text-zinc-400">
                {workflow.key} · {t('workflows.version', { version: String(workflow.version) })} ·{' '}
                {workflow.bound_to.length === 0
                    ? t('workflows.unbound')
                    : t('workflows.boundTo', { types: workflow.bound_to.join(', ') })}
            </p>
            {workflow.version !== workflow.latest && (
                <p className="mb-4 rounded border border-amber-300 p-3 text-sm dark:border-amber-700">
                    {t('workflows.oldVersion', {
                        version: String(workflow.version),
                        latest: String(workflow.latest),
                    })}
                </p>
            )}

            <h2 className="mb-2 text-lg font-semibold">{t('workflows.statesHeading')}</h2>
            <ol aria-label={t('workflows.statesHeading')} className="mb-6 flex flex-wrap gap-2">
                {definition.states.map((state) => (
                    <li
                        key={state.key}
                        data-category={state.category}
                        className="rounded-md border border-zinc-300 px-3 py-2 dark:border-zinc-700"
                    >
                        <span className="font-medium">{state.label}</span>{' '}
                        <span className="text-sm text-zinc-600 dark:text-zinc-400">
                            ({categoryLabel(state.category)}
                            {state.key === definition.initial ? `, ${t('workflows.initial')}` : ''})
                        </span>
                    </li>
                ))}
            </ol>

            <h2 className="mb-2 text-lg font-semibold">{t('workflows.transitionsHeading')}</h2>
            <ul aria-label={t('workflows.transitionsHeading')} className="mb-6 flex flex-col gap-2">
                {definition.transitions.map((transition) => {
                    const rules = rulesOf(transition);
                    return (
                        <li
                            key={transition.key}
                            className="rounded-md border border-zinc-300 p-2 text-sm dark:border-zinc-700"
                        >
                            <p className="font-medium">{transition.label}</p>
                            <dl className="grid grid-cols-[auto_1fr] gap-x-3">
                                <dt>{t('workflows.transitionFrom')}</dt>
                                <dd>{fromLabel(definition, transition)}</dd>
                                <dt>{t('workflows.transitionTo')}</dt>
                                <dd>{stateLabel(definition, transition.to)}</dd>
                                <dt>{t('workflows.transitionRules')}</dt>
                                <dd>{rules.length === 0 ? t('workflows.noRules') : rules.join('; ')}</dd>
                            </dl>
                        </li>
                    );
                })}
            </ul>

            <h2 className="mb-2 text-lg font-semibold">{t('workflows.documents')}</h2>
            {documents.length === 0 ? (
                <p className="mb-6 text-sm text-zinc-700 dark:text-zinc-300">{t('workflows.noDocuments')}</p>
            ) : (
                <ul aria-label={t('workflows.documents')} className="mb-6 flex flex-wrap gap-2">
                    {documents.map((document) => (
                        <li key={document.artifact}>
                            <ActionLink
                                uiId={`workflows.document:${document.artifact}`}
                                label={`${document.artifact} · ${stateLabel(definition, document.state)}`}
                                href={documentPath(document.artifact)}
                                className="inline-block rounded-md border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600"
                            >
                                {document.artifact} · {stateLabel(definition, document.state)}
                            </ActionLink>
                        </li>
                    ))}
                </ul>
            )}

            <h2 className="mb-2 text-lg font-semibold">{t('workflows.versions')}</h2>
            <ul aria-label={t('workflows.versions')} className="mb-6 flex flex-wrap gap-2">
                {workflow.versions.map((entry) => (
                    <li key={entry.version}>
                        <ActionLink
                            uiId={`workflows.version:${entry.version}`}
                            label={t('workflows.showVersion', { version: String(entry.version) })}
                            href={`/workflows/${workflow.id}?version=${entry.version}`}
                            aria-current={entry.version === workflow.version ? 'true' : undefined}
                            className={`inline-block rounded-md border px-2 py-1 text-sm ${entry.version === workflow.version ? 'border-sky-700 font-semibold' : 'border-zinc-300 dark:border-zinc-600'}`}
                        >
                            {entry.version === workflow.latest
                                ? `${t('workflows.version', { version: String(entry.version) })} (${t('workflows.newest')})`
                                : t('workflows.version', { version: String(entry.version) })}
                        </ActionLink>
                    </li>
                ))}
            </ul>

            <h2 className="mb-2 text-lg font-semibold">{t('workflows.editor')}</h2>
            <p className="mb-2 max-w-prose text-sm text-zinc-700 dark:text-zinc-300">
                {t('workflows.editorHint', {
                    permissions: vocabulary.permissions.join(', '),
                    conditions: conditions === '' ? t('workflows.noHooks') : conditions,
                    hooks: hooks === '' ? t('workflows.noHooks') : hooks,
                })}
            </p>
            {can_manage ? (
                <form onSubmit={(event) => void save(event)} className="flex flex-col gap-3">
                    <label className="block text-sm">
                        {t('workflows.definition')}
                        <TextArea
                            uiId="workflows.definition"
                            label={t('workflows.definition')}
                            labelled
                            name="definition"
                            rows={rowsFor(definitionText(definition))}
                            required
                            spellCheck={false}
                            defaultValue={definitionText(definition)}
                            className="mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 font-mono text-sm dark:border-zinc-600 dark:bg-zinc-900"
                        />
                    </label>
                    {error !== null && <Alert>{error}</Alert>}
                    <ActionButton
                        uiId="workflows.save-version"
                        label={t('workflows.saveVersion')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            ) : (
                <>
                    <p className="mb-2 text-sm text-zinc-700 dark:text-zinc-300">{t('workflows.noRight')}</p>
                    <pre className="whitespace-pre-wrap rounded-md border border-zinc-300 p-3 text-sm dark:border-zinc-700">
                        {definitionText(definition)}
                    </pre>
                </>
            )}
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
