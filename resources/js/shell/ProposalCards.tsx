import { useCallback, useEffect, useState } from 'react';

import { CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert } from '../ui/controls';
import { primaryAction } from '../ui/surfaces';
import { decide, loadCards, shownValue, type Card } from './proposalApi';

/** The list reloads on this timer; a press and a new answer reload it at once. */
const RELOAD_MS = 10_000;

/**
 * The agent's proposals as cards (CHT-09.4): the command, its values and the state. A waiting card
 * has "Bestätigen" and "Ablehnen" for a person who may decide it; confirming runs the command once,
 * as that person. `space` is the space of the chat, or null in the private conversation; `version`
 * changes when a new answer arrived, which reloads the list.
 */
export default function ProposalCards({ space, version = 0 }: { space: number | null; version?: number }) {
    const [cards, setCards] = useState<Card[]>([]);
    const [problem, setProblem] = useState<string | null>(null);
    const reload = useCallback(() => {
        loadCards(space).then(setCards, () => setCards([]));
    }, [space]);
    useEffect(reload, [reload, version]);
    useEffect(() => {
        const timer = window.setInterval(reload, RELOAD_MS);
        return () => window.clearInterval(timer);
    }, [reload]);
    const press = (decision: 'confirm' | 'reject', id: number) => {
        decide(decision, id).then(
            () => {
                setProblem(null);
                reload();
            },
            (error: unknown) => {
                setProblem(t('agent.decideFailed', { reason: error instanceof CommandError ? error.message : '' }));
                reload();
            },
        );
    };
    if (cards.length === 0) return null;
    return (
        <section className="flex flex-col gap-2" aria-label={t('agent.proposals')} data-proposal-cards>
            <h3 className="font-semibold">{t('agent.proposals')}</h3>
            <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('agent.proposalsIntro')}</p>
            {problem !== null && <Alert>{problem}</Alert>}
            <ul className="flex flex-col gap-2">
                {cards.map((card) => (
                    <li
                        key={card.id}
                        data-proposal={card.id}
                        data-state={card.state}
                        className="rounded-md border border-zinc-300 p-2 dark:border-zinc-600"
                    >
                        <p className="font-semibold">
                            <code>{card.command}</code>
                        </p>
                        {card.description !== '' && <p className="text-sm">{card.description}</p>}
                        <dl className="text-sm">
                            {Object.entries(card.input).map(([name, value]) => (
                                <div key={name} className="flex flex-wrap gap-1">
                                    <dt className="font-semibold">{name}:</dt>
                                    <dd className="break-words whitespace-pre-wrap">{shownValue(value)}</dd>
                                </div>
                            ))}
                        </dl>
                        <p role="status" className="text-sm text-zinc-700 dark:text-zinc-300">
                            {t(`agent.${card.state}`, { status: String(card.status ?? '') })}
                        </p>
                        {(card.canDecide || card.canReject) && (
                            <div className="mt-1 flex flex-wrap gap-2">
                                {card.canDecide && (
                                    <ActionButton
                                        uiId={`agent.confirm:${card.id}`}
                                        label={t('agent.confirm')}
                                        onPress={() => press('confirm', card.id)}
                                        className={`${primaryAction} px-3 py-1`}
                                    />
                                )}
                                {card.canReject && (
                                    <ActionButton
                                        uiId={`agent.reject:${card.id}`}
                                        label={t('agent.reject')}
                                        onPress={() => press('reject', card.id)}
                                        className="inline-flex items-center rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600"
                                    />
                                )}
                            </div>
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
}
