import { router } from '@inertiajs/react';
import { useEffect, useState } from 'react';

import { command } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert } from '../ui/controls';
import { primaryAction, sheet } from '../ui/surfaces';
import { load, partLabel, personName, roleName, stateLabel, statusPath, type Status } from './api';

// The approval panel beside a document (#45, ANF-08): per role its part (RACI or DACI), and per person
// who holds it their state. Renders nothing while loading or when the document has no approvals to show.
export default function Panel({ artifact }: { artifact: string }) {
    const [status, setStatus] = useState<Status | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        let current = true;
        void load(artifact).then((loaded) => {
            if (current) setStatus(loaded);
        });
        return () => {
            current = false;
        };
    }, [artifact]);

    if (status === null || !status.approvable || status.rules.length === 0) return null;

    async function approve() {
        setBusy(true);
        setError(null);
        try {
            setStatus((await command('POST', statusPath(artifact))) as Status);
            router.reload();
        } catch (failure) {
            setError(t('approvals.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <aside aria-labelledby="approvals-title" className={`${sheet} self-start text-sm`}>
            <h2 id="approvals-title" className="mb-2 text-lg font-semibold">
                {t('approvals.title')}
            </h2>
            <p className="mb-2">
                {t(status.method === 'daci' ? 'approvals.methodDaci' : 'approvals.methodRaci')} ·{' '}
                <span className="font-semibold">{t(status.approved ? 'approvals.approved' : 'approvals.pending')}</span>
            </p>
            <ul className="flex flex-col gap-3">
                {status.rules.map((rule) => (
                    <li key={rule.rule_id}>
                        <p className="font-semibold">
                            {rule.letter} · {partLabel(status.method, rule.part)}: {roleName(rule)}
                        </p>
                        <ul aria-label={roleName(rule)} className="flex flex-col gap-1">
                            {rule.holders.map((holder) => (
                                <li key={holder.person.id}>
                                    {personName(holder.person)}: {stateLabel(holder.state)}
                                </li>
                            ))}
                            {rule.unnamed > 0 && <li>{t('approvals.unnamed', { count: String(rule.unnamed) })}</li>}
                        </ul>
                        {rule.approval !== null && (
                            <p className="text-zinc-600 dark:text-zinc-400">
                                {t('approvals.by', {
                                    person: personName(rule.approval.approver),
                                    at: new Date(rule.approval.at).toLocaleString('de-DE'),
                                })}
                            </p>
                        )}
                    </li>
                ))}
            </ul>
            {error !== null && <Alert>{error}</Alert>}
            {status.may_approve && (
                <ActionButton
                    uiId="approvals.approve"
                    label={t('approvals.approve')}
                    disabledReason={busy ? t('ui.busy') : null}
                    onPress={() => void approve()}
                    className={`${primaryAction} mt-3 px-4 py-2`}
                />
            )}
        </aside>
    );
}
