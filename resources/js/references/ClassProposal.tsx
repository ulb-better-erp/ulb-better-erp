import { router } from '@inertiajs/react';
import { useState } from 'react';

import { command } from '../http/command';
import { t, type TextKey } from '../i18n';
import { ActionButton, Alert } from '../ui/controls';
import type { ClassView } from './ClassBadge';

const kindLabel: Record<string, TextKey> = {
    name: 'references.kindName',
    matriculation: 'references.kindMatriculation',
    mail: 'references.kindMail',
    birth_date: 'references.kindBirthDate',
    iban: 'references.kindIban',
};

/** The kinds of personal data as the page names them, in the server's order; an unknown kind by its key. */
export function kindsText(kinds: string[]): string {
    return kinds.map((kind) => (kindLabel[kind] ? t(kindLabel[kind]) : kind)).join(', ');
}

/**
 * What the personal data check proposes for an artefact (CLS-02.8): the class and the kinds found, never a
 * value. Who may decide accepts (sets the class) or dismisses it; where the class is not admitted, the data
 * has to leave the text. Nothing shows without a proposal.
 */
export default function ClassProposal({ view, canDecide }: { view: ClassView; canDecide: boolean }) {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const proposal = view.proposal;
    if (proposal === null) return null;
    const path = `/api/references/${encodeURIComponent(view.reference)}/class`;
    async function decide(accept: boolean) {
        setBusy(true);
        setError(null);
        try {
            if (accept) await command('PUT', path, { class: proposal?.class });
            else
                await command(
                    'DELETE',
                    `${path}/proposal?kinds=${encodeURIComponent(proposal?.kinds.join(',') ?? '')}`,
                );
            router.reload();
        } catch (failure) {
            setError((failure as Error).message);
        } finally {
            setBusy(false);
        }
    }
    const waiting = busy ? t('ui.busy') : null;
    return (
        <div
            data-proposal={proposal.class}
            className="mb-3 rounded border border-amber-300 bg-amber-50 p-3 text-sm dark:border-amber-700 dark:bg-amber-950"
        >
            <p>
                {t('references.proposal', { class: proposal.class, kinds: kindsText(proposal.kinds) })}{' '}
                {!proposal.acceptable && t('references.proposalNotHere', { class: proposal.class })}
            </p>
            {canDecide && (
                <p className="mt-2 flex flex-wrap gap-2">
                    {proposal.acceptable && (
                        <ActionButton
                            uiId="references.proposal-accept"
                            label={t('references.proposalAccept', { class: proposal.class })}
                            disabledReason={waiting}
                            onPress={() => void decide(true)}
                            className="rounded-md border border-zinc-400 px-2 py-1"
                        />
                    )}
                    <ActionButton
                        uiId="references.proposal-dismiss"
                        label={t('references.proposalDismiss')}
                        disabledReason={waiting}
                        onPress={() => void decide(false)}
                        className="rounded-md border border-zinc-400 px-2 py-1"
                    />
                </p>
            )}
            {error !== null && <Alert className="mt-2">{error}</Alert>}
        </div>
    );
}
