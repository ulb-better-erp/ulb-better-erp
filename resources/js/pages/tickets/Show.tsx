import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { t } from '../../i18n';
import { command } from '../../http/command';
import type { BadgeInfo } from '../../references/badges';
import Linked from '../../references/Linked';
import ClassBadge, { type ClassView } from '../../references/ClassBadge';
import AiHelp from '../../references/AiHelp';
import ClassProposal from '../../references/ClassProposal';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { entryPath, send } from '../../tickets/api';
import { insertText, notePath, renderPath } from '../../tickets/handling';
import CategoryPanel, { type TicketCategory } from '../../tickets/CategoryPanel';
import RoutingPanel from '../../tickets/RoutingPanel';
import TeamTools, { statusLabel, type Deadline } from '../../tickets/TeamTools';
import { ActionButton, Alert, TextArea } from '../../ui/controls';
import { ChecklistPanel, type Checklist } from '../../work-items/Panels';
import { clearSent } from '../../ui/fields';
import { primaryAction } from '../../ui/surfaces';

interface Entry {
    id: number;
    side: 'requester' | 'team';
    author_id: number | null;
    author: string | null;
    body: string;
    internal: boolean;
    at: string;
}

interface Props {
    ticket: {
        id: number;
        ref: string;
        subject: string;
        status: string;
        desk: string | null;
        role: 'team' | 'requester';
        requester: { name: string | null; email: string | null };
        deadline?: Deadline | null;
        overdue?: boolean;
        /** Its confidentiality class (CLS-02.13). */
        class: ClassView;
        /** The team's only (issue 47). */
        category?: TicketCategory | null;
        entries: Entry[];
    };
    limits: { body: number };
    /** The space's text blocks, for the team only (#50). */
    text_blocks: { id: number; title: string }[];
    statuses: string[];
    /** The team's checklist of the ticket (#391); `null` for the requester. */
    checklist: Checklist | null;
    /** Entries linked to the ticket, such as the work items made from it (WI-06). */
    linked: { other: BadgeInfo }[];
}

function authorOf(entry: Entry, ticket: Props['ticket']): string {
    if (entry.author !== null) return entry.author;
    if (entry.side === 'team') return t('tickets.teamSide');
    return ticket.requester.email ?? t('tickets.unknownRequester');
}

/** One ticket with its entries and the answer field (TKT-01..03, #49). */
export default function Show({ ticket, limits, text_blocks, statuses, checklist, linked }: Props) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [text, setText] = useState('');
    const [asNote, setAsNote] = useState(false);
    const team = ticket.role === 'team';

    async function reply(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setBusy(true);
        setError(null);
        const sent = text;
        try {
            await send('POST', asNote ? notePath(ticket.id) : entryPath(ticket.id), { body: sent });
            setText(clearSent(sent));
            router.reload();
        } catch (failure) {
            setError(t('tickets.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    async function insert(blockId: number) {
        setError(null);
        try {
            const answer = (await command('GET', renderPath(ticket.id, blockId))) as { text: string };
            setText((current) => insertText(current, answer.text));
        } catch (failure) {
            setError(t('tickets.failed', { message: (failure as Error).message }));
        }
    }

    return (
        <Page title={`${ticket.ref} ${ticket.subject}`}>
            <p className="mb-4 flex flex-wrap gap-3 text-sm text-zinc-600 dark:text-zinc-400">
                <ClassBadge value={ticket.class.class} />
                {ticket.desk !== null && <span>{ticket.desk}</span>}
                <span>
                    {t('tickets.requester')}:{' '}
                    {ticket.requester.name ?? ticket.requester.email ?? t('tickets.unknownRequester')}
                </span>
                <span>
                    {t('tickets.status')}: {statusLabel(ticket.status)}
                </span>
            </p>
            <ClassProposal view={ticket.class} canDecide={team} />
            <AiHelp view={ticket.class} />
            {team && <RoutingPanel ticketId={ticket.id} />}
            {team && <CategoryPanel ticketId={ticket.id} category={ticket.category ?? null} />}
            {team && <Linked artifact={ticket.ref} linked={linked} />}
            {team && (
                <TeamTools
                    ticketId={ticket.id}
                    status={ticket.status}
                    statuses={statuses}
                    deadline={ticket.deadline ?? null}
                    overdue={ticket.overdue ?? false}
                />
            )}
            {checklist !== null && (
                <section aria-labelledby="ticket-checklist" className="mb-6">
                    <h2 id="ticket-checklist" className="mb-2 text-lg font-semibold">
                        {t('workItems.panels.checklist')}
                    </h2>
                    <ChecklistPanel checklist={checklist} />
                </section>
            )}
            <ol aria-label={ticket.ref} className="mb-6 flex flex-col gap-3">
                {ticket.entries.map((entry) => (
                    <li
                        key={entry.id}
                        className={`rounded-md border p-3 ${
                            entry.internal
                                ? 'border-amber-300 bg-amber-50 dark:border-amber-700 dark:bg-amber-950'
                                : entry.side === 'team'
                                  ? 'border-sky-300 dark:border-sky-700'
                                  : 'border-zinc-300 dark:border-zinc-700'
                        }`}
                    >
                        <p className="mb-1 flex flex-wrap gap-3 text-sm text-zinc-600 dark:text-zinc-400">
                            {entry.internal && <span className="font-medium">{t('ticketHandling.internal')}</span>}
                            <span className="font-medium">{authorOf(entry, ticket)}</span>
                            <span>{new Date(entry.at).toLocaleString('de-DE')}</span>
                        </p>
                        <p className="whitespace-pre-wrap">{entry.body}</p>
                    </li>
                ))}
            </ol>
            <form onSubmit={(event) => void reply(event)} className="flex max-w-2xl flex-col gap-3">
                {team && text_blocks.length > 0 && (
                    <div role="group" aria-label={t('ticketHandling.textBlocks')} className="flex flex-wrap gap-2">
                        <span className="text-sm">{t('ticketHandling.textBlocks')}:</span>
                        {text_blocks.map((block) => (
                            <ActionButton
                                key={block.id}
                                uiId={`tickets.text-block:${block.id}`}
                                label={t('ticketHandling.insert', { title: block.title })}
                                onPress={() => void insert(block.id)}
                                className="rounded-md border border-zinc-400 px-2 py-1 text-sm"
                            >
                                {block.title}
                            </ActionButton>
                        ))}
                    </div>
                )}
                {team && (
                    <ActionButton
                        uiId="tickets.as-note"
                        label={t('ticketHandling.asNote')}
                        checked={asNote}
                        onPress={() => setAsNote(!asNote)}
                        title={t('ticketHandling.internalHint')}
                        className="self-start rounded-md border border-zinc-400 px-3 py-1 aria-checked:bg-sky-100 dark:aria-checked:bg-sky-900"
                    />
                )}
                <label className="block text-sm">
                    {asNote ? t('ticketHandling.internal') : t('tickets.reply')}
                    <TextArea
                        uiId="tickets.reply"
                        label={asNote ? t('ticketHandling.internal') : t('tickets.reply')}
                        labelled
                        name="body"
                        value={text}
                        onChange={(event) => setText(event.target.value)}
                        maxLength={limits.body}
                        rows={4}
                        required
                        className="mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900"
                    />
                </label>
                {error !== null && <Alert>{error}</Alert>}
                <ActionButton
                    uiId="tickets.send-reply"
                    label={asNote ? t('ticketHandling.sendNote') : t('tickets.sendReply')}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={`${primaryAction} self-start px-4 py-2`}
                />
            </form>
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
