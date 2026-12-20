import { type FormEvent, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, Select } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { type Parties as Loaded, type Party, partiesPath, withParty, withoutParty } from './types';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** A text field of a submitted form; `''` for a missing one. */
function text(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
}

// Who a requirement is for (issue 76, STK-02, STK-05): its stakeholders and its product owner, who find it on
// their page "Meine Anforderungen" and never see the team's work items. Shown to who sees the space; writers
// name and remove them.
export default function Parties({ requirementId }: { requirementId: number }) {
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const path = partiesPath(requirementId);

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
            const owner = parties.find((party) => party.role === 'product_owner');
            const answer = await command('PUT', path, {
                stakeholders: parties.filter((party) => party.role === 'stakeholder').map((party) => party.user_id),
                product_owner: owner === undefined ? null : owner.user_id,
            });
            setLoaded(answer as Loaded);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    }

    const add = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        const role = text(data, 'role') === 'product_owner' ? 'product_owner' : 'stakeholder';
        void save(withParty(loaded.parties, Number(text(data, 'person')), role));
    };

    return (
        <section aria-labelledby="parties-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="parties-title" className="mb-2 text-lg font-semibold">
                {t('requirements.parties.title')}
            </h2>
            {loaded.parties.length === 0 ? (
                <p>{t('requirements.parties.none')}</p>
            ) : (
                <ul aria-label={t('requirements.parties.title')} className="flex flex-col gap-1">
                    {loaded.parties.map((party) => (
                        <li key={`${party.user_id}-${party.role}`} className="flex flex-wrap items-center gap-2">
                            <span>
                                {t('requirements.parties.party', {
                                    name: party.name,
                                    role: t(`requirements.parties.roles.${party.role}`),
                                })}
                            </span>
                            {loaded.may_write && (
                                <ActionButton
                                    uiId={`requirements.party-remove:${uiKey(`${party.user_id}-${party.role}`)}`}
                                    label={t('requirements.parties.remove', { name: party.name })}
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
            {loaded.may_write && loaded.choices.length > 0 && (
                <form onSubmit={add} className="mt-3 flex flex-col gap-3">
                    <label className="block">
                        {t('requirements.parties.person')}
                        <Select
                            uiId="requirements.party-person"
                            label={t('requirements.parties.person')}
                            labelled
                            name="person"
                            options={loaded.choices.map((choice) => ({ value: String(choice.id), label: choice.name }))}
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('requirements.parties.role')}
                        <Select
                            uiId="requirements.party-role"
                            label={t('requirements.parties.role')}
                            labelled
                            name="role"
                            options={[
                                { value: 'stakeholder', label: t('requirements.parties.roles.stakeholder') },
                                { value: 'product_owner', label: t('requirements.parties.roles.product_owner') },
                            ]}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="requirements.party-add"
                        label={t('requirements.parties.add')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
        </section>
    );
}
