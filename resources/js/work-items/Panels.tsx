import { router } from '@inertiajs/react';
import { type FormEvent, Fragment, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, ActionLink, Alert, Field, FieldError } from '../ui/controls';
import { clearSent } from '../ui/fields';
import Icon from '../ui/Icon';
import { primaryAction } from '../ui/surfaces';
import { fullPagePath } from './detailMode';
import { duration } from './duration';

export type LinkKind = 'blocks' | 'is_blocked_by' | 'relates_to';

export interface LinkRow {
    id: number;
    kind: LinkKind;
    other: string;
    other_number: number;
    other_title: string;
    other_state: string;
}

export interface Checklist {
    artifact: string;
    entries: { id: number; text: string; done: boolean }[];
    done: number;
    total: number;
    may_write: boolean;
}

export interface Flow {
    per_column: { column: string; ms: number }[];
    flow_ms: number;
    waiting_ms: number;
    efficiency_percent: number | null;
    done: boolean;
}

function messageOf(failure: unknown): string {
    return failure instanceof CommandError ? failure.message : String(failure);
}

/**
 * Runs a change, then reloads `only` the props it touched; the error stays for the form.
 * Resolves to whether the change went through, so a failed send keeps the typed text (DS-FRM-05).
 */
export async function change(run: () => Promise<unknown>, only: string[], fail: (message: string | null) => void) {
    fail(null);
    try {
        await run();
        router.reload({ only });
        return true;
    } catch (failure) {
        fail(messageOf(failure));
        return false;
    }
}

// Links to other work items (WI-05): blocks, is blocked by, relates to.
export function LinksPanel({
    number,
    links,
    blocked,
    kinds,
    mayWrite,
}: {
    number: number;
    links: LinkRow[];
    blocked: boolean;
    kinds: LinkKind[];
    mayWrite: boolean;
}) {
    const [error, setError] = useState<string | null>(null);
    const [to, setTo] = useState('');
    const add = (kind: LinkKind) => {
        const sent = to;
        void change(
            () => command('POST', `/api/work-items/${number}/links`, { to: Number(sent), kind }),
            ['links'],
            setError,
        ).then((done) => done && setTo(clearSent(sent)));
    };
    const noRight = mayWrite ? null : t('workItems.noWriteRight');
    return (
        <>
            {blocked && <p className="mb-2 font-semibold text-red-700 dark:text-red-300">{t('workItems.blocked')}</p>}
            {links.length === 0 ? (
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noLinks')}</p>
            ) : (
                <ul aria-label={t('workItems.panels.links')} className="flex flex-col gap-2 text-sm">
                    {links.map((link) => (
                        <li key={link.id} className="flex flex-wrap items-center gap-2">
                            <span>{t(`workItems.linkKinds.${link.kind}`)}</span>
                            <ActionLink
                                uiId={`work-items.link:${link.id}`}
                                label={`${link.other} ${link.other_title}`}
                                href={fullPagePath(link.other_number)}
                                className="inline-flex py-1 underline"
                            />
                            <ActionButton
                                uiId={`work-items.unlink:${link.id}`}
                                label={t('workItems.unlink', { ref: link.other })}
                                disabledReason={noRight}
                                onPress={() =>
                                    void change(
                                        () => command('DELETE', `/api/work-items/${number}/links/${link.id}`),
                                        ['links'],
                                        setError,
                                    )
                                }
                                className="ml-auto flex items-center rounded-md p-2 hover:bg-zinc-200 dark:hover:bg-zinc-800"
                            >
                                <Icon name="remove" />
                            </ActionButton>
                        </li>
                    ))}
                </ul>
            )}
            <div className="mt-4 flex flex-wrap items-end gap-2">
                <label className="flex flex-col gap-1">
                    <span className="text-sm">{t('workItems.linkTo')}</span>
                    <Field
                        uiId="work-items.link-to"
                        label={t('workItems.linkTo')}
                        labelled
                        error={error}
                        errorId="work-items.link-error"
                        inputMode="numeric"
                        value={to}
                        onChange={(event) => setTo(event.target.value.trim())}
                        disabled={!mayWrite}
                        className="rounded-md border border-zinc-300 bg-white px-2 py-1 font-mono dark:border-zinc-700 dark:bg-zinc-900"
                    />
                </label>
                {kinds.map((kind) => (
                    <ActionButton
                        key={kind}
                        uiId={`work-items.link-as:${kind}`}
                        label={t('workItems.linkAs', { kind: t(`workItems.linkKinds.${kind}`) })}
                        disabledReason={noRight}
                        onPress={() => add(kind)}
                        className="rounded-md border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600"
                    />
                ))}
                <FieldError id="work-items.link-error" error={error} className="w-full" />
            </div>
        </>
    );
}

// The checklist (WI-04): tick, add, remove.
export function ChecklistPanel({ checklist }: { checklist: Checklist }) {
    const [error, setError] = useState<string | null>(null);
    const [text, setText] = useState('');
    const base = `/api/checklists/${checklist.artifact}`;
    const noRight = checklist.may_write ? null : t('workItems.noWriteRight');
    const submit = (event: FormEvent) => {
        event.preventDefault();
        const sent = text;
        void change(() => command('POST', base, { text: sent }), ['checklist'], setError).then(
            (done) => done && setText(clearSent(sent)),
        );
    };
    return (
        <>
            <p className="text-sm">
                {t('workItems.checklistProgress', {
                    done: String(checklist.done),
                    total: String(checklist.total),
                })}
            </p>
            {checklist.entries.length === 0 ? (
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noEntries')}</p>
            ) : (
                <ul aria-label={t('workItems.panels.checklist')} className="flex flex-col gap-2 text-sm">
                    {checklist.entries.map((entry) => (
                        <li key={entry.id} className="flex flex-wrap items-center gap-2">
                            <label className="flex items-center gap-2">
                                {/* Uncontrolled: the tick shows at once; the reload brings the stored state. */}
                                <Field
                                    key={`${entry.id}:${String(entry.done)}`}
                                    uiId={`work-items.entry:${entry.id}`}
                                    label={entry.text}
                                    labelled
                                    type="checkbox"
                                    defaultChecked={entry.done}
                                    disabled={!checklist.may_write}
                                    onChange={(event) => {
                                        const done = event.target.checked;
                                        void change(
                                            () => command('PATCH', `${base}/${entry.id}`, { done }),
                                            ['checklist'],
                                            setError,
                                        );
                                    }}
                                />
                                <span>{entry.text}</span>
                            </label>
                            <ActionButton
                                uiId={`work-items.entry-remove:${entry.id}`}
                                label={t('workItems.removeEntry', { text: entry.text })}
                                disabledReason={noRight}
                                onPress={() =>
                                    void change(() => command('DELETE', `${base}/${entry.id}`), ['checklist'], setError)
                                }
                                className="ml-auto flex items-center rounded-md p-2 hover:bg-zinc-200 dark:hover:bg-zinc-800"
                            >
                                <Icon name="remove" />
                            </ActionButton>
                        </li>
                    ))}
                </ul>
            )}
            <form onSubmit={submit} className="mt-4 flex flex-wrap items-end gap-2">
                <label className="flex flex-col gap-1">
                    <span className="text-sm">{t('workItems.newEntry')}</span>
                    <Field
                        uiId="work-items.new-entry"
                        label={t('workItems.newEntry')}
                        labelled
                        error={error}
                        errorId="work-items.entry-error"
                        value={text}
                        maxLength={500}
                        onChange={(event) => setText(event.target.value)}
                        disabled={!checklist.may_write}
                        className="rounded-md border border-zinc-300 bg-white px-2 py-1 dark:border-zinc-700 dark:bg-zinc-900"
                    />
                </label>
                <ActionButton
                    uiId="work-items.add-entry"
                    label={t('workItems.addEntry')}
                    type="submit"
                    disabledReason={noRight}
                    className={`${primaryAction} px-3 py-1.5`}
                />
                <FieldError id="work-items.entry-error" error={error} className="w-full" />
            </form>
        </>
    );
}

interface EventRow {
    id: number;
    action: string;
    occurred_at: string;
    fields: string[];
}

// The flow figures and the timeline of events (WI-07); the timeline comes from the event log.
export function HistoryPanel({ artifact, flow }: { artifact: string; flow: Flow }) {
    const [events, setEvents] = useState<EventRow[] | null>(null);
    const [failed, setFailed] = useState<string | null>(null);
    useEffect(() => {
        let active = true;
        command('GET', `/api/events/${artifact}`)
            .then((answer) => {
                if (active) setEvents(((answer as { events?: EventRow[] }).events ?? []) as EventRow[]);
            })
            .catch((failure: unknown) => {
                if (active) setFailed(messageOf(failure));
            });
        return () => {
            active = false;
        };
    }, [artifact]);
    return (
        <>
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 text-sm">
                <dt>{t('workItems.flowTime')}</dt>
                <dd>{duration(flow.flow_ms)}</dd>
                <dt>{t('workItems.waitingTime')}</dt>
                <dd>{duration(flow.waiting_ms)}</dd>
                <dt>{t('workItems.efficiency')}</dt>
                <dd>
                    {flow.efficiency_percent === null
                        ? t('workItems.noEfficiency')
                        : t('workItems.efficiencyValue', { percent: String(flow.efficiency_percent) })}
                </dd>
            </dl>
            <h3 className="mt-2 font-semibold">{t('workItems.perColumn')}</h3>
            <dl aria-label={t('workItems.perColumn')} className="grid grid-cols-[auto_1fr] gap-x-3 text-sm">
                {flow.per_column.map((column) => (
                    <Fragment key={column.column}>
                        <dt>{column.column}</dt>
                        <dd>{duration(column.ms)}</dd>
                    </Fragment>
                ))}
            </dl>
            <h3 className="mt-2 font-semibold">{t('workItems.timeline')}</h3>
            {failed !== null && <Alert>{failed}</Alert>}
            {events !== null && events.length === 0 && (
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noEvents')}</p>
            )}
            {events !== null && events.length > 0 && (
                <ol aria-label={t('workItems.timeline')} className="flex flex-col gap-2 text-sm">
                    {events.map((event) => (
                        <li key={event.id}>
                            {new Date(event.occurred_at).toLocaleString('de-DE')} · {event.action}
                            {event.fields.length > 0 && <span> ({event.fields.join(', ')})</span>}
                        </li>
                    ))}
                </ol>
            )}
        </>
    );
}
