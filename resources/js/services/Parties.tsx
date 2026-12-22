import { type FormEvent, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, Select } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import {
    choiceOf,
    namingOf,
    type Parties as Loaded,
    type Party,
    partiesPath,
    ROLE_CHOICES,
    type RoleChoice,
    withParty,
    withoutParty,
} from './parties';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** A text field of a submitted form; `''` for a missing one. */
function text(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
}

// Who carries a service draft (SLC-09.1, SLC-09.2): its product owner, project lead and the expert group of each
// decision point. Shown to whoever reads the draft; its editors name them. The product owner is replaced, never
// removed.
export default function Parties({ serviceId }: { serviceId: number }) {
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const path = partiesPath(serviceId);

    useEffect(() => {
        let current = true;
        void command('GET', path)
            .then((answer) => {
                if (current) setLoaded(answer as Loaded);
            })
            .catch((failure: unknown) => {
                if (current) setError(failure instanceof CommandError ? failure.message : String(failure));
            });
        return () => {
            current = false;
        };
    }, [path]);

    if (loaded === null) return error === null ? null : <Alert>{error}</Alert>;

    async function save(parties: Party[]) {
        setBusy(true);
        setError(null);
        try {
            setLoaded((await command('PUT', path, { ...namingOf(parties) })) as Loaded);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    }

    const add = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        const choice = ROLE_CHOICES.find((role) => role === text(data, 'role')) ?? 'project_lead';
        void save(withParty(loaded.parties, Number(text(data, 'person')), choice));
    };

    const roleName = (choice: RoleChoice) => t(`services.parties.roles.${choice}`);

    return (
        <section aria-labelledby="service-parties-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="service-parties-title" className="mb-2 text-lg font-semibold">
                {t('services.parties.title')}
            </h2>
            {loaded.parties.length === 0 ? (
                <p>{t('services.parties.none')}</p>
            ) : (
                <ul aria-label={t('services.parties.title')} className="flex flex-col gap-1">
                    {loaded.parties.map((party) => (
                        <li key={`${party.user_id}-${choiceOf(party)}`} className="flex flex-wrap items-center gap-2">
                            <span>
                                {t('services.parties.party', { name: party.name, role: roleName(choiceOf(party)) })}
                            </span>
                            {loaded.may_edit && party.role !== 'product_owner' && (
                                <ActionButton
                                    uiId={`services.party-remove:${uiKey(`${party.user_id}-${choiceOf(party)}`)}`}
                                    label={t('services.parties.remove', {
                                        name: party.name,
                                        role: roleName(choiceOf(party)),
                                    })}
                                    disabledReason={busy ? t('ui.busy') : null}
                                    onPress={() => void save(withoutParty(loaded.parties, party))}
                                    className="rounded-md border border-zinc-400 px-3 py-1"
                                />
                            )}
                        </li>
                    ))}
                </ul>
            )}
            {error !== null && <Alert>{error}</Alert>}
            {loaded.may_edit && loaded.choices.length > 0 && (
                <form onSubmit={add} className="mt-3 flex flex-col gap-3">
                    <label className="block">
                        {t('services.parties.person')}
                        <Select
                            uiId="services.party-person"
                            label={t('services.parties.person')}
                            labelled
                            name="person"
                            options={loaded.choices.map((choice) => ({ value: String(choice.id), label: choice.name }))}
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('services.parties.role')}
                        <Select
                            uiId="services.party-role"
                            label={t('services.parties.role')}
                            labelled
                            name="role"
                            options={ROLE_CHOICES.map((choice) => ({ value: choice, label: roleName(choice) }))}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="services.party-add"
                        label={t('services.parties.add')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
        </section>
    );
}
