import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, Alert, Field, Select } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Row {
    kind: string;
    /** Empty for the MCP door, which stands for every client behind it. */
    model: string;
    cleared_up_to: string;
    allowed: boolean[];
}

/** One of the viewer's own MCP clients (CLS-03.4). */
interface Client {
    id: number;
    name: string;
    model: string;
    cleared_up_to: string;
    revoked: boolean;
}

interface Props {
    classes: string[];
    rows: Row[];
    clients: Client[];
    client_models: string[];
    /** Zone V3 issues no client tokens. */
    issues_clients: boolean;
}

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** The text of field `name` of a form; empty when missing. */
function textOf(form: FormData, name: string): string {
    const value = form.get(name);
    return typeof value === 'string' ? value : '';
}

/** The viewer's MCP clients: each names one model the admin listed; its token is shown once. */
function Clients({ clients, models }: { clients: Client[]; models: string[] }) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [token, setToken] = useState<string | null>(null);

    async function run(action: () => Promise<unknown>, then: (answer: unknown) => void) {
        setBusy(true);
        setError(null);
        try {
            then(await action());
        } catch (failure) {
            setError(t('aiClearance.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    function register(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const form = new FormData(event.currentTarget);
        const body = { name: textOf(form, 'name'), model: textOf(form, 'model') };
        void run(
            () => command('POST', '/api/ai-clients', body),
            (answer) => {
                setToken((answer as { token: string }).token);
                router.reload({ only: ['clients'] });
            },
        );
    }

    function revoke(client: Client) {
        void run(
            () => command('DELETE', `/api/ai-clients?id=${client.id}`),
            () => router.reload({ only: ['clients'] }),
        );
    }

    return (
        <section aria-labelledby="ai-clients" className="mt-8 max-w-prose">
            <h2 id="ai-clients" className="mb-1 text-lg font-semibold">
                {t('aiClearance.clients')}
            </h2>
            <p className="mb-3 text-sm text-zinc-700 dark:text-zinc-300">{t('aiClearance.clientsIntro')}</p>
            {error !== null && <Alert className="mb-3">{error}</Alert>}
            {token !== null && (
                <p role="status" className="mb-3 text-sm">
                    {t('aiClearance.tokenOnce')} <code className="font-mono break-all">{token}</code>
                </p>
            )}
            {clients.length > 0 && (
                <ul aria-label={t('aiClearance.clients')} className="mb-4 flex flex-col gap-2">
                    {clients.map((client) => (
                        <li
                            key={client.id}
                            className="flex flex-wrap items-center gap-3 rounded-md border border-zinc-300 p-2 dark:border-zinc-700"
                        >
                            <span className="font-medium">{client.name}</span>
                            <span className="text-sm">
                                {t('aiClearance.clientModel', { model: client.model, class: client.cleared_up_to })}
                            </span>
                            {client.revoked ? (
                                <span className="text-sm">{t('aiClearance.revoked')}</span>
                            ) : (
                                <ActionButton
                                    uiId={`ai-clearance.revoke:${client.id}`}
                                    label={t('aiClearance.revoke', { name: client.name })}
                                    disabledReason={busy ? t('ui.busy') : null}
                                    onPress={() => revoke(client)}
                                    className="rounded-md border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600"
                                >
                                    {t('aiClearance.revokeShort')}
                                </ActionButton>
                            )}
                        </li>
                    ))}
                </ul>
            )}
            {models.length === 0 ? (
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('aiClearance.noModels')}</p>
            ) : (
                <form onSubmit={register} className="flex max-w-md flex-col gap-3">
                    <label className="block text-sm">
                        {t('aiClearance.clientName')}
                        <Field
                            uiId="ai-clearance.clientName"
                            label={t('aiClearance.clientName')}
                            labelled
                            name="name"
                            required
                            maxLength={80}
                            className={field}
                        />
                    </label>
                    <label className="block text-sm">
                        {t('aiClearance.clientModelField')}
                        <Select
                            uiId="ai-clearance.clientModel"
                            label={t('aiClearance.clientModelField')}
                            labelled
                            name="model"
                            required
                            options={models.map((model) => ({ value: model, label: model }))}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="ai-clearance.register"
                        label={t('aiClearance.register')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
        </section>
    );
}

const cell = 'border-b border-zinc-200 px-3 py-2 text-left dark:border-zinc-700';

/** Which AI may get what (CLS-03.14): every model against the classes this zone admits. */
export default function AiClearance({ classes, rows, clients, client_models, issues_clients }: Props) {
    return (
        <Page title={t('aiClearance.title')}>
            <p className="max-w-prose text-zinc-700 dark:text-zinc-300">{t('aiClearance.intro')}</p>
            {rows.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('aiClearance.none')}</p>
            ) : (
                <table className="mt-4 border-collapse text-sm">
                    <caption className="sr-only">{t('aiClearance.caption')}</caption>
                    <thead>
                        <tr>
                            <th scope="col" className={cell}>
                                {t('aiClearance.model')}
                            </th>
                            <th scope="col" className={cell}>
                                {t('aiClearance.kind')}
                            </th>
                            <th scope="col" className={cell}>
                                {t('aiClearance.cleared')}
                            </th>
                            {classes.map((name) => (
                                <th key={name} scope="col" className={cell}>
                                    {name}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody>
                        {rows.map((row) => (
                            <tr key={`${row.kind}/${row.model}`}>
                                <th scope="row" className={`${cell} font-medium`}>
                                    {row.model || t('aiClearance.mcpDoor')}
                                </th>
                                <td className={`${cell} font-mono`}>{row.kind}</td>
                                <td className={cell}>{row.cleared_up_to}</td>
                                {row.allowed.map((allowed, index) => (
                                    <td key={classes[index]} className={cell} data-allowed={allowed}>
                                        {allowed ? t('aiClearance.allowed') : t('aiClearance.refused')}
                                    </td>
                                ))}
                            </tr>
                        ))}
                    </tbody>
                </table>
            )}
            {issues_clients && <Clients clients={clients} models={client_models} />}
        </Page>
    );
}

AiClearance.layout = (page: ReactNode) => <Shell>{page}</Shell>;
