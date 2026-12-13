import { router } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';

import Panel from '../../approvals/Panel';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert, TextArea } from '../../ui/controls';
import { clearSent } from '../../ui/fields';
import { primaryAction } from '../../ui/surfaces';
import { call, categoryLabel, transitionPath, type State } from '../../workflows/api';

interface Person {
    id: number;
    name: string | null;
}

interface Props {
    document: {
        artifact: { id: string; kind: string; title: string; url: string };
        workflow: { id: number; key: string; name: string; version: number };
        state: State;
        states: State[];
        assigned: boolean;
        assignee: Person | null;
        resolution: string | null;
        transitions: { key: string; label: string; to: string; needs_comment: boolean }[];
        history: {
            transition: string;
            from: string;
            to: string;
            actor: Person | null;
            comment: string | null;
            at: string;
        }[];
    };
    max_comment: number;
}

function personName(person: Person | null): string {
    if (person === null) return t('workflows.document.somePerson');
    return person.name ?? t('workflows.document.unknownUser');
}

// The workflow state of one document (issue 38, WF-01): where it stands, what the viewer may do next, and
// how it got here. The server checks every transition again.
export default function Document({ document, max_comment }: Props) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [comment, setComment] = useState('');
    const label = (key: string) => document.states.find((state) => state.key === key)?.label ?? key;
    const anyComment = document.transitions.some((transition) => transition.needs_comment);

    async function run(key: string) {
        setBusy(true);
        setError(null);
        const sent = comment;
        try {
            await call(
                'POST',
                transitionPath(document.artifact.id),
                sent.trim() === '' ? { transition: key } : { transition: key, comment: sent },
            );
            setComment(clearSent(sent));
            router.reload();
        } catch (failure) {
            setError(t('workflows.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <Page title={t('workflows.document.title', { ref: document.artifact.id })}>
            <div className="grid gap-4 lg:grid-cols-[1fr_20rem]">
                <div className="min-w-0">
                    <p className="mb-2">
                        <ActionLink
                            uiId="workflows.artifact"
                            label={t('workflows.document.artifact', {
                                ref: document.artifact.id,
                                title: document.artifact.title,
                                kind: document.artifact.kind,
                            })}
                            href={document.artifact.url}
                            className="inline-block py-1 font-semibold underline"
                        >
                            {document.artifact.id} {document.artifact.title}
                        </ActionLink>
                    </p>
                    <p className="mb-4 text-sm text-zinc-600 dark:text-zinc-400">
                        {t('workflows.document.workflow', {
                            name: document.workflow.name,
                            version: String(document.workflow.version),
                        })}
                    </p>

                    <h2 className="mb-2 text-lg font-semibold">{t('workflows.document.progress')}</h2>
                    <ol aria-label={t('workflows.document.progress')} className="mb-4 flex flex-wrap gap-2">
                        {document.states.map((state) => (
                            <li
                                key={state.key}
                                aria-current={state.key === document.state.key ? 'step' : undefined}
                                className={`rounded-md border px-3 py-1 text-sm ${state.key === document.state.key ? 'border-sky-700 font-semibold' : 'border-zinc-300 dark:border-zinc-700'}`}
                            >
                                {state.label}
                            </li>
                        ))}
                    </ol>
                    <dl className="mb-6 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
                        <dt>{t('workflows.document.state')}</dt>
                        <dd>
                            {document.state.label} ({categoryLabel(document.state.category)})
                        </dd>
                        <dt>{t('workflows.document.assignee')}</dt>
                        <dd>{document.assigned ? personName(document.assignee) : t('workflows.document.nobody')}</dd>
                        <dt>{t('workflows.document.resolution')}</dt>
                        <dd>{document.resolution ?? t('workflows.document.noResolution')}</dd>
                    </dl>

                    <h2 className="mb-2 text-lg font-semibold">{t('workflows.document.actions')}</h2>
                    {document.transitions.length === 0 ? (
                        <p className="mb-6">{t('workflows.document.noActions')}</p>
                    ) : (
                        <div className="mb-6 flex max-w-2xl flex-col gap-3">
                            {anyComment && (
                                <label className="block text-sm">
                                    {t('workflows.document.comment', { max: String(max_comment) })}
                                    <TextArea
                                        uiId="workflows.comment"
                                        label={t('workflows.document.comment', { max: String(max_comment) })}
                                        labelled
                                        name="comment"
                                        rows={3}
                                        maxLength={max_comment}
                                        value={comment}
                                        onChange={(event) => setComment(event.target.value)}
                                        className="mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900"
                                    />
                                </label>
                            )}
                            {error !== null && <Alert>{error}</Alert>}
                            <div className="flex flex-wrap gap-2">
                                {document.transitions.map((transition, index) => (
                                    <ActionButton
                                        key={transition.key}
                                        uiId={`workflows.transition:${transition.key}`}
                                        label={transition.label}
                                        disabledReason={busy ? t('ui.busy') : null}
                                        onPress={() => void run(transition.key)}
                                        className={
                                            index === 0
                                                ? `${primaryAction} px-4 py-2`
                                                : 'rounded-md border border-zinc-300 px-4 py-2 dark:border-zinc-600'
                                        }
                                    />
                                ))}
                            </div>
                        </div>
                    )}

                    <h2 className="mb-2 text-lg font-semibold">{t('workflows.document.history')}</h2>
                    {document.history.length === 0 ? (
                        <p>{t('workflows.document.noHistory')}</p>
                    ) : (
                        <ol aria-label={t('workflows.document.history')} className="flex flex-col gap-2">
                            {document.history.map((entry, index) => (
                                <li
                                    key={index}
                                    className="rounded-md border border-zinc-300 p-2 text-sm dark:border-zinc-700"
                                >
                                    <p className="flex flex-wrap gap-3 text-zinc-600 dark:text-zinc-400">
                                        <span className="font-medium">{personName(entry.actor)}</span>
                                        <span>{new Date(entry.at).toLocaleString('de-DE')}</span>
                                    </p>
                                    <p>
                                        {t('workflows.document.entry', {
                                            transition: entry.transition,
                                            from: label(entry.from),
                                            to: label(entry.to),
                                        })}
                                    </p>
                                    {entry.comment !== null && <p className="whitespace-pre-wrap">{entry.comment}</p>}
                                </li>
                            ))}
                        </ol>
                    )}
                </div>
                <Panel artifact={document.artifact.id} />
            </div>
        </Page>
    );
}

Document.layout = (page: ReactNode) => <Shell>{page}</Shell>;
