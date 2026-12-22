import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { t } from '../../i18n';
import ClassBadge from '../../references/ClassBadge';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { send, storePath, textOf } from '../../tickets/api';
import { ActionButton, ActionLink, Alert, Field, TextArea } from '../../ui/controls';
import { uiKey } from '../../ui/registry';
import { primaryAction } from '../../ui/surfaces';

interface Desk {
    id: number;
    name: string;
}

interface OwnTicket {
    id: number;
    ref: string;
    subject: string;
    status: string;
    /** Its confidentiality class (CLS-02.14). */
    class: string;
    desk: string | null;
    created_at: string;
}

interface Props {
    desks: Desk[];
    mine: { tickets: OwnTicket[]; more: boolean };
    limits: { subject: number; body: number };
}

const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** The portal (TKT-01, #49): open desks, a request to one of them, the own requests. */
export default function Index({ desks, mine, limits }: Props) {
    const [desk, setDesk] = useState<Desk | null>(desks.length === 1 ? desks[0]! : null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    async function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (desk === null) return;
        const form = new FormData(event.currentTarget);
        setBusy(true);
        setError(null);
        try {
            const ticket = (await send('POST', storePath(desk.id), {
                subject: textOf(form, 'subject'),
                body: textOf(form, 'body'),
            })) as { id: number };
            router.visit(`/tickets/${ticket.id}`);
        } catch (failure) {
            setError(t('tickets.failed', { message: (failure as Error).message }));
            setBusy(false);
        }
    }

    return (
        <Page title={t('tickets.portalTitle')}>
            <p className="mb-4 text-zinc-700 dark:text-zinc-300">{t('tickets.portalIntro')}</p>
            <section aria-labelledby="tickets-desks" className="mb-6">
                <h2 id="tickets-desks" className="mb-2 text-lg font-semibold">
                    {t('tickets.desks')}
                </h2>
                {desks.length === 0 ? (
                    <p className="text-zinc-700 dark:text-zinc-300">{t('tickets.noDesks')}</p>
                ) : (
                    <ul className="flex flex-wrap gap-2">
                        {desks.map((choice) => (
                            <li key={choice.id}>
                                <ActionButton
                                    uiId={`tickets.desk:${choice.id}`}
                                    label={t('tickets.chooseDesk', { desk: choice.name })}
                                    checked={desk?.id === choice.id}
                                    onPress={() => setDesk(choice)}
                                    className="rounded-md border border-zinc-400 px-3 py-1 hover:bg-zinc-200 aria-checked:bg-sky-100 dark:hover:bg-zinc-800 dark:aria-checked:bg-sky-900"
                                >
                                    {choice.name}
                                </ActionButton>
                            </li>
                        ))}
                    </ul>
                )}
            </section>
            {desk !== null && (
                <section aria-labelledby="tickets-new" className="mb-6">
                    <h2 id="tickets-new" className="mb-2 text-lg font-semibold">
                        {t('tickets.newRequest', { desk: desk.name })}
                    </h2>
                    <form onSubmit={(event) => void submit(event)} className="flex max-w-2xl flex-col gap-3">
                        <label className="block text-sm">
                            {t('tickets.subject')}
                            <Field
                                uiId="tickets.subject"
                                label={t('tickets.subject')}
                                labelled
                                name="subject"
                                maxLength={limits.subject}
                                required
                                className={input}
                            />
                        </label>
                        <label className="block text-sm">
                            {t('tickets.body')}
                            <TextArea
                                uiId="tickets.body"
                                label={t('tickets.body')}
                                labelled
                                name="body"
                                maxLength={limits.body}
                                rows={6}
                                required
                                className={input}
                            />
                        </label>
                        {error !== null && <Alert>{error}</Alert>}
                        <ActionButton
                            uiId="tickets.send"
                            label={t('tickets.send')}
                            type="submit"
                            disabledReason={busy ? t('ui.busy') : null}
                            className={`${primaryAction} self-start px-4 py-2`}
                        />
                    </form>
                </section>
            )}
            <section aria-labelledby="tickets-mine">
                <h2 id="tickets-mine" className="mb-2 text-lg font-semibold">
                    {t('tickets.mine')}
                </h2>
                {mine.tickets.length === 0 ? (
                    <p className="text-zinc-700 dark:text-zinc-300">{t('tickets.noMine')}</p>
                ) : (
                    <ul aria-label={t('tickets.mine')} className="flex flex-col gap-2">
                        {mine.tickets.map((ticket) => (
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
                                    {ticket.desk !== null && <span>{ticket.desk}</span>}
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
            </section>
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
