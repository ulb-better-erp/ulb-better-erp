import { router } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';

import { command } from '../../http/command';
import { t } from '../../i18n';
import { apiPath, board, SEGMENT_OF, servicePath, type Column, type Detail, type Summary } from '../../services/types';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert, Field, Select } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    services: Summary[];
    owners: [number, string][];
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

function Entry({ service }: { service: Summary }) {
    return (
        <li className="flex flex-col gap-1 rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
            <span className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700">
                {service.service_id}
            </span>
            <ActionLink
                uiId={`services.open:${service.id}`}
                label={t('services.open', { name: service.name })}
                href={servicePath(service.id)}
                className="inline-block py-1 font-semibold underline"
            >
                {service.name}
            </ActionLink>
            <p className="w-full">{service.short_description}</p>
            <span className={muted}>{t('services.status', { status: service.status })}</span>
            <span className={muted}>{t('services.unit', { unit: service.owner_unit })}</span>
            <span className={muted}>{t('services.visibility', { visibility: service.visibility })}</span>
        </li>
    );
}

/** A new draft needs a unit, a name and a short description; the server checks everything again. */
function NewDraft({ owners }: { owners: [number, string][] }) {
    const [unit, setUnit] = useState(String(owners[0]?.[0] ?? ''));
    const [name, setName] = useState('');
    const [short, setShort] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function save() {
        setBusy(true);
        setError(null);
        try {
            const created = (await command('POST', apiPath(), {
                owner_unit_id: Number(unit),
                values: { name, shortDescription: short },
            })) as Detail;
            router.visit(servicePath(created.id));
        } catch (failure) {
            setError(t('services.failed', { message: (failure as Error).message }));
            setBusy(false);
        }
    }

    return (
        <form
            aria-label={t('services.new')}
            className="mt-6 max-w-md rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
        >
            <h2 className="mb-2 font-semibold">{t('services.new')}</h2>
            <label className="mb-4 block text-sm">
                {t('services.newUnit')}
                <Select
                    uiId="services.new.unit"
                    label={t('services.newUnit')}
                    labelled
                    required
                    options={owners.map(([id, label]) => ({ value: String(id), label }))}
                    value={unit}
                    onChange={(event) => setUnit(event.target.value)}
                    className={input}
                />
            </label>
            <label className="mb-4 block text-sm">
                {t('services.newName')}
                <Field
                    uiId="services.new.name"
                    label={t('services.newName')}
                    labelled
                    required
                    maxLength={120}
                    value={name}
                    onChange={(event) => setName(event.target.value)}
                    className={input}
                />
            </label>
            <label className="mb-4 block text-sm">
                {t('services.newShort')}
                <Field
                    uiId="services.new.short"
                    label={t('services.newShort')}
                    labelled
                    required
                    maxLength={300}
                    value={short}
                    onChange={(event) => setShort(event.target.value)}
                    className={input}
                />
            </label>
            {error !== null && <Alert className="mb-2">{error}</Alert>}
            <ActionButton
                uiId="services.new.save"
                label={t('services.newSave')}
                type="submit"
                disabledReason={busy ? t('services.saving') : null}
                className={`${primaryAction} px-4 py-2`}
            />
        </form>
    );
}

/** One sub-column of a phase: its drafts, or a dash when empty. */
function Cell({ label, services }: { label: string; services: Summary[] }) {
    return (
        <div>
            <h3 className="mb-1 text-sm font-semibold">{label}</h3>
            {services.length === 0 ? (
                <p className={muted}>{t('services.noneHere')}</p>
            ) : (
                <ul aria-label={label} className="flex flex-col gap-2">
                    {services.map((service) => (
                        <Entry key={service.id} service={service} />
                    ))}
                </ul>
            )}
        </div>
    );
}

/** A phase as a column with its sub-columns "in Arbeit" and "bereit" (SVC-03); the last has no decision point. */
function PhaseColumn({ column }: { column: Column }) {
    const phase = t(`services.phases.${column.phase}`);
    return (
        <li className="flex min-w-0 flex-col gap-3 rounded-md bg-zinc-100 p-2 dark:bg-zinc-800">
            <p className="text-xs font-semibold tracking-wide text-zinc-600 uppercase dark:text-zinc-400">
                {t(`services.segments.${SEGMENT_OF[column.phase]}`)}
            </p>
            <h2 className="font-semibold">{phase}</h2>
            <Cell label={t('services.working', { phase })} services={column.working} />
            {column.point !== null && (
                <Cell label={t('services.readyFor', { phase, point: String(column.point) })} services={column.ready} />
            )}
        </li>
    );
}

// The service register (issue 92, SVC-06, SVC-09) as a board of the five phases (issue 91, SVC-03): the internal services of the library, fed from the drafts.
export default function Index({ services, owners }: Props) {
    return (
        <Page title={t('services.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('services.intro')}</p>
            {services.length === 0 ? (
                <p>{t('services.empty')}</p>
            ) : (
                <ol aria-label={t('services.list')} className="grid grid-cols-1 gap-3 lg:grid-cols-5">
                    {board(services).map((column) => (
                        <PhaseColumn key={column.phase} column={column} />
                    ))}
                </ol>
            )}
            {owners.length > 0 && <NewDraft owners={owners} />}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
