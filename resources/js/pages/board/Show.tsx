import { router } from '@inertiajs/react';
import { type DragEvent, type ReactNode, useState } from 'react';

import { CARD_TYPE, draggedCard, movePath, partLabel, targetsOf, type Target } from '../../board/moves';
import { type Density, densityOf, storeDensity } from '../../board/density';
import type { Board, BoardCard, BoardColumn, BoardPart } from '../../board/types';
import { command, CommandError } from '../../http/command';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert } from '../../ui/controls';

interface Props {
    board: Board;
}

// The Kanban board of a space (#26, BRD-03, BRD-04): columns with their WIP limit in the header, split
// columns with the sub-columns "in Arbeit" and "fertig", cards moved by drag and drop or, without a
// mouse, with the card's "verschieben" button and a target. A move into a done column closes the
// GitLab issue; the server refuses a drop over a WIP limit and the page shows why.
export default function Show({ board }: Props) {
    const [error, setError] = useState<string | null>(null);
    const [choosing, setChoosing] = useState<number | null>(null);
    const [density, setDensity] = useState<Density>(() => densityOf(window.localStorage));
    const toggleDensity = () => {
        const next: Density = density === 'compact' ? 'normal' : 'compact';
        storeDensity(window.localStorage, next);
        setDensity(next);
    };
    const noRight = board.may_move ? null : t('board.noMoveRight');

    const move = async (id: number, target: Omit<Target, 'label'>) => {
        setError(null);
        setChoosing(null);
        try {
            await command('POST', movePath(id), { column_id: target.column, part: target.part });
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        router.reload({ only: ['board'] });
    };

    const drop = (column: BoardColumn, part: BoardPart) => (event: DragEvent<HTMLElement>) => {
        event.preventDefault();
        const id = draggedCard(event.dataTransfer.getData(CARD_TYPE));
        if (id !== null && board.may_move) void move(id, { column: column.id, part: part.key });
    };

    return (
        <Page title={t('board.title', { space: board.space.name })}>
            <ActionButton
                uiId="board.density"
                label={t('board.compact')}
                checked={density === 'compact'}
                onPress={toggleDensity}
                className="mb-4 rounded-md border border-zinc-400 px-3 py-1 aria-checked:bg-sky-100 dark:aria-checked:bg-sky-900"
            />
            {error !== null && <Alert className="mb-4">{error}</Alert>}
            <ul aria-label={t('board.columns')} className="flex gap-2 overflow-x-auto pb-2">
                {board.columns.map((column) => (
                    <li
                        key={column.id}
                        aria-labelledby={`column-${column.id}`}
                        className={`flex w-56 shrink-0 flex-col gap-2 rounded-md border bg-white p-2 dark:bg-zinc-900 ${
                            column.over ? 'border-red-700' : 'border-zinc-300 dark:border-zinc-700'
                        }`}
                    >
                        <h2
                            id={`column-${column.id}`}
                            className="flex items-center justify-between gap-2 font-semibold"
                        >
                            <span>{column.name}</span>
                            <span
                                className={`rounded px-2 py-0.5 text-xs font-medium ${
                                    column.over ? 'text-red-700 dark:text-red-300' : 'bg-zinc-200 dark:bg-zinc-700'
                                }`}
                            >
                                {t('board.wip', { wip: column.wip })}
                                {column.over && <span className="sr-only"> {t('board.overWip')}</span>}
                            </span>
                        </h2>
                        {column.parts.map((part) => (
                            <section
                                key={part.key}
                                aria-label={t('board.cards', { column: column.name, part: partLabel(column, part) })}
                                onDragOver={(event) => {
                                    if (board.may_move) event.preventDefault();
                                }}
                                onDrop={drop(column, part)}
                                className="flex grow flex-col gap-2"
                            >
                                {column.split && <h3 className="text-xs font-medium">{part.label}</h3>}
                                {part.cards.length === 0 ? (
                                    <p className="text-xs text-zinc-600 dark:text-zinc-400">{t('board.empty')}</p>
                                ) : (
                                    <ul className="flex flex-col gap-2">
                                        {part.cards.map((card) => (
                                            <Card
                                                key={card.id}
                                                card={card}
                                                compact={density === 'compact'}
                                                targets={choosing === card.id ? targetsOf(board, card.id) : null}
                                                noRight={noRight}
                                                onChoose={() => setChoosing(choosing === card.id ? null : card.id)}
                                                onMove={(target) => void move(card.id, target)}
                                            />
                                        ))}
                                    </ul>
                                )}
                            </section>
                        ))}
                    </li>
                ))}
            </ul>
        </Page>
    );
}

function Card({
    card,
    compact,
    targets,
    noRight,
    onChoose,
    onMove,
}: {
    card: BoardCard;
    compact: boolean;
    targets: Target[] | null;
    noRight: string | null;
    onChoose: () => void;
    onMove: (target: Target) => void;
}) {
    return (
        <li
            draggable={noRight === null}
            onDragStart={(event) => event.dataTransfer.setData(CARD_TYPE, String(card.id))}
            className="flex flex-col gap-1 rounded border border-zinc-300 bg-white p-2 text-sm dark:border-zinc-700 dark:bg-zinc-900"
        >
            <ActionLink
                uiId={`board.card:${card.id}`}
                label={t('board.open', { ref: `WI-${card.id}`, title: card.title })}
                href={`/work-items/${card.id}`}
                className="flex flex-col text-left hover:bg-zinc-100 dark:hover:bg-zinc-800"
            >
                <span className="font-mono text-xs">WI-{card.id}</span>{' '}
                <span className="font-medium">{card.title}</span>
            </ActionLink>
            <span className="flex flex-wrap items-center gap-2 text-xs">
                {!compact && card.checklist[1] > 0 && (
                    <span>
                        {t('board.checklist', { done: String(card.checklist[0]), total: String(card.checklist[1]) })}
                    </span>
                )}
                {card.blocked && (
                    <span className="font-semibold text-red-700 dark:text-red-300">{t('workItems.blocked')}</span>
                )}
                {!compact && card.sync_state === 'pending' && <span>{t('board.pending')}</span>}
                <ActionButton
                    uiId={`board.move:${card.id}`}
                    label={t('board.move', { ref: `WI-${card.id}` })}
                    disabledReason={noRight}
                    expanded={targets !== null}
                    onPress={onChoose}
                    className="rounded border border-zinc-300 px-2 py-1 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
                />
            </span>
            {targets !== null && (
                <span
                    role="group"
                    aria-label={t('board.targets', { ref: `WI-${card.id}` })}
                    className="flex flex-col gap-1"
                >
                    {targets.map((target) => (
                        <ActionButton
                            key={`${target.column}:${target.part}`}
                            uiId={`board.target:${card.id}-${target.column}-${target.part}`}
                            label={t('board.moveTo', { ref: `WI-${card.id}`, target: target.label })}
                            onPress={() => onMove(target)}
                            className="rounded px-2 py-1 text-left text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
                        >
                            {target.label}
                        </ActionButton>
                    ))}
                </span>
            )}
        </li>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
