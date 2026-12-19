import { router } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, Alert, Field, Select } from '../../ui/controls';
import { clearSent } from '../../ui/fields';
import { uiKey } from '../../ui/registry';
import { primaryAction } from '../../ui/surfaces';

interface Connection {
    kind: string;
    cleared_up_to: string;
    requested_up_to: string | null;
    requested_by_you: boolean;
}

interface Link {
    kind: string;
    service: string;
    state: 'linked' | 'suspended';
    reason: string | null;
    data_class: string;
}

interface Props {
    connections: Connection[];
    links: Link[];
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const secondary = 'rounded-md border border-zinc-400 px-3 py-1 dark:border-zinc-500';
const CLASSES = ['V1', 'V2', 'V3'];

/** The UI ID slot of one link: the kind and the service, as one key. */
function unlinkKey(kind: string, service: string): string {
    return uiKey(`${kind}/${service}`);
}

/** One connection kind: its clearance, a pending raise, and the services linked to it. */
function Kind({ connection, links }: { connection: Connection; links: Link[] }) {
    const { kind } = connection;
    const [chosen, setChosen] = useState(connection.cleared_up_to);
    const [service, setService] = useState('');
    const [message, setMessage] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const heading = `data-connection-${kind}`;

    async function run(call: () => Promise<unknown>, done: (answer: unknown) => string | null = () => null) {
        setBusy(true);
        setError(null);
        setMessage(null);
        try {
            const answer = await call();
            setMessage(done(answer));
            router.reload();
        } catch (failure) {
            setError(t('connections.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    const clear = () =>
        run(
            () => command('PUT', `/api/data-connections/${encodeURIComponent(kind)}`, { class: chosen }),
            (answer) =>
                (answer as { status?: string }).status === 'requested'
                    ? t('connections.requested', { kind, class: chosen })
                    : t('connections.changed', { kind, class: chosen }),
        );
    const link = () =>
        run(
            () => command('POST', `/api/data-connections/${encodeURIComponent(kind)}/links`, { kind, service }),
            () => {
                setService(clearSent(service));
                return null;
            },
        );
    const unlink = (target: string) =>
        run(() =>
            command(
                'DELETE',
                `/api/data-connections/${encodeURIComponent(kind)}/links?service=${encodeURIComponent(target)}`,
            ),
        );

    return (
        <section aria-labelledby={heading} className="rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
            <h2 id={heading} className="font-semibold">
                {kind}
            </h2>
            <p>{t('connections.cleared', { class: connection.cleared_up_to })}</p>
            {connection.requested_up_to !== null && (
                <p className={muted}>
                    {t(connection.requested_by_you ? 'connections.requestedByYou' : 'connections.requestedByOther', {
                        class: connection.requested_up_to,
                    })}
                </p>
            )}
            <form
                aria-label={t('connections.changeFor', { kind })}
                className="mt-2 flex flex-wrap items-end gap-2"
                onSubmit={(event) => {
                    event.preventDefault();
                    void clear();
                }}
            >
                <label className="block text-sm">
                    {t('connections.newClass', { kind })}
                    <Select
                        uiId={`connections.class:${kind}`}
                        label={t('connections.newClass', { kind })}
                        labelled
                        options={CLASSES.map((value) => ({
                            value,
                            label: t('connections.classOption', { class: value }),
                        }))}
                        value={chosen}
                        onChange={(event) => setChosen(event.target.value)}
                        className={input}
                    />
                </label>
                <ActionButton
                    uiId={`connections.change:${kind}`}
                    label={t('connections.changeFor', { kind })}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={secondary}
                >
                    {t('connections.change')}
                </ActionButton>
            </form>
            {links.length === 0 ? (
                <p className={`${muted} mt-3`}>{t('connections.noLinks')}</p>
            ) : (
                <ul aria-label={t('connections.links')} className="mt-3 flex flex-col gap-2">
                    {links.map((entry) => (
                        <li
                            key={entry.service}
                            className="flex flex-wrap items-center gap-3 rounded-md border border-zinc-300 p-2 dark:border-zinc-700"
                        >
                            <span className="font-mono">{entry.service}</span>
                            <span
                                className={
                                    entry.state === 'suspended'
                                        ? 'rounded border border-red-700 px-2 text-sm text-red-800 dark:border-red-400 dark:text-red-300'
                                        : 'rounded border border-zinc-400 px-2 text-sm'
                                }
                            >
                                {t(entry.state === 'suspended' ? 'connections.suspended' : 'connections.linked')}
                            </span>
                            <span className={muted}>{t('connections.dataClass', { class: entry.data_class })}</span>
                            {entry.reason !== null && <span className={muted}>{entry.reason}</span>}
                            <ActionButton
                                uiId={`connections.unlink:${unlinkKey(kind, entry.service)}`}
                                label={t('connections.unlinkOne', { service: entry.service, kind })}
                                onPress={() => void unlink(entry.service)}
                                disabledReason={busy ? t('ui.busy') : null}
                                className={secondary}
                            >
                                {t('connections.unlink')}
                            </ActionButton>
                        </li>
                    ))}
                </ul>
            )}
            <form
                aria-label={t('connections.linkFor', { kind })}
                className="mt-3 flex flex-wrap items-end gap-2"
                onSubmit={(event) => {
                    event.preventDefault();
                    void link();
                }}
            >
                <label className="block text-sm">
                    {t('connections.service')}
                    <Field
                        uiId={`connections.service:${kind}`}
                        label={t('connections.service')}
                        labelled
                        required
                        maxLength={255}
                        value={service}
                        onChange={(event) => setService(event.target.value)}
                        className={input}
                    />
                </label>
                <ActionButton
                    uiId={`connections.link:${kind}`}
                    label={t('connections.linkFor', { kind })}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={`${primaryAction} px-4 py-2`}
                >
                    {t('connections.link')}
                </ActionButton>
            </form>
            {message !== null && (
                <p role="status" className={`${muted} mt-2`}>
                    {message}
                </p>
            )}
            {error !== null && <Alert className="mt-2">{error}</Alert>}
        </section>
    );
}

// The connections to external systems (issue 369, DAC-01): what each is cleared for and which services send over it.
export default function Index({ connections, links }: Props) {
    return (
        <Page title={t('connections.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('connections.intro')}</p>
            <div className="flex max-w-3xl flex-col gap-4">
                {connections.map((connection) => (
                    <Kind
                        key={connection.kind}
                        connection={connection}
                        links={links.filter((entry) => entry.kind === connection.kind)}
                    />
                ))}
            </div>
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
