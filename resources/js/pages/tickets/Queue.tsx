import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { t } from '../../i18n';
import ClassBadge from '../../references/ClassBadge';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { deskPath, send, textOf } from '../../tickets/api';
import PullButton from '../../tickets/PullButton';
import { deadlineLabel, statusLabel, type Deadline } from '../../tickets/TeamTools';
import { ActionButton, ActionLink, Alert, Field } from '../../ui/controls';
import { uiKey } from '../../ui/registry';
import { primaryAction } from '../../ui/surfaces';

interface QueueTicket {
    id: number;
    ref: string;
    subject: string;
    status: string;
    /** Its confidentiality class (CLS-02.14). */
    class: string;
    channel: string;
    requester: { id: number | null; name: string | null; email: string | null };
    created_at: string;
    deadline: Deadline | null;
    overdue: boolean;
}

interface Props {
    space: { id: number; name: string };
    desk: { name: string; open: boolean } | null;
    manages: boolean;
    page: { tickets: QueueTicket[]; more: boolean };
    limits: { desk_name: number };
}

const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

function deskState(desk: Props['desk']): string {
    if (desk === null) return t('tickets.deskNone');
    return desk.open ? t('tickets.deskIsOpen', { name: desk.name }) : t('tickets.deskClosed');
}

/** The service team's queue of a space (TKT-01..03, #49), with the desk settings for who manages the space. */
export default function Queue({ space, desk, manages, page, limits }: Props) {
    const [open, setOpen] = useState(desk?.open ?? false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    async function saveDesk(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const form = new FormData(event.currentTarget);
        setBusy(true);
        setError(null);
        try {
            await send('PUT', deskPath(space.id), {
                name: textOf(form, 'name'),
                open,
            });
            router.reload();
        } catch (failure) {
            setError(t('tickets.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <Page title={t('tickets.queueTitle', { space: space.name })}>
            <section aria-labelledby="tickets-desk" className="mb-6">
                <h2 id="tickets-desk" className="mb-2 text-lg font-semibold">
                    {t('tickets.desk')}
                </h2>
                <p className="mb-2 text-zinc-700 dark:text-zinc-300">{deskState(desk)}</p>
                {manages && (
                    <form onSubmit={(event) => void saveDesk(event)} className="flex max-w-md flex-col gap-3">
                        <label className="block text-sm">
                            {t('tickets.deskName')}
                            <Field
                                uiId="tickets.desk-name"
                                label={t('tickets.deskName')}
                                labelled
                                name="name"
                                defaultValue={desk?.name ?? space.name}
                                maxLength={limits.desk_name}
                                required
                                className={input}
                            />
                        </label>
                        <ActionButton
                            uiId="tickets.desk-open"
                            label={t('tickets.deskOpen')}
                            checked={open}
                            onPress={() => setOpen(!open)}
                            className="self-start rounded-md border border-zinc-400 px-3 py-1 aria-checked:bg-sky-100 dark:aria-checked:bg-sky-900"
                        />
                        {error !== null && <Alert>{error}</Alert>}
                        <ActionButton
                            uiId="tickets.desk-save"
                            label={t('tickets.deskSave')}
                            type="submit"
                            disabledReason={busy ? t('ui.busy') : null}
                            className={`${primaryAction} self-start px-4 py-2`}
                        />
                    </form>
                )}
                <p className="mt-3">
                    <ActionLink
                        uiId="tickets.text-blocks"
                        label={t('ticketHandling.manageTextBlocks')}
                        href={`/ticket-text-blocks/${space.id}`}
                        className="inline-block py-1 underline"
                    />
                </p>
            </section>
            <PullButton spaceId={space.id} />
            {page.tickets.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('tickets.noTickets')}</p>
            ) : (
                <ul aria-label={t('tickets.queueTitle', { space: space.name })} className="flex flex-col gap-2">
                    {page.tickets.map((ticket) => (
                        <li key={ticket.id} className="rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
                            <ActionLink
                                uiId={`tickets.open:${uiKey(ticket.ref)}`}
                                label={t('tickets.open', { ref: ticket.ref })}
                                href={`/tickets/${ticket.id}`}
                                className="font-mono underline"
                            >
                                {ticket.ref}
                            </ActionLink>{' '}
                            <ClassBadge value={ticket.class} /> <span>{ticket.subject}</span>
                            <p className="flex flex-wrap gap-3 text-sm text-zinc-600 dark:text-zinc-400">
                                <span>
                                    {ticket.requester.name ?? ticket.requester.email ?? t('tickets.unknownRequester')}
                                </span>
                                <span>
                                    {ticket.channel === 'mail' ? t('tickets.channelMail') : t('tickets.channelPortal')}
                                </span>
                                <span>{statusLabel(ticket.status)}</span>
                                <span
                                    className={
                                        ticket.overdue ? 'font-medium text-red-700 dark:text-red-300' : undefined
                                    }
                                >
                                    {deadlineLabel(ticket.deadline)}
                                    {ticket.overdue && ` – ${t('ticketHandling.overdue')}`}
                                </span>
                                <span>
                                    {t('tickets.createdAt', {
                                        at: new Date(ticket.created_at).toLocaleString('de-DE'),
                                    })}
                                </span>
                            </p>
                        </li>
                    ))}
                </ul>
            )}
        </Page>
    );
}

Queue.layout = (page: ReactNode) => <Shell>{page}</Shell>;
