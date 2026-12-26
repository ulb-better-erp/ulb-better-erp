import { router } from '@inertiajs/react';
import { type DragEvent, type ReactNode, useState } from 'react';

import {
    CARD_TYPE,
    cellLabel,
    draggedCard,
    isAnchor,
    movePath,
    type Place,
    placesOf,
    type QueueSpot,
    rankStep,
    type Target,
    targetsOf,
} from '../../board/moves';
import { type Density, densityOf, storeDensity } from '../../board/density';
import Setup from '../../board/Setup';
import type { Board, BoardCard, BoardPart } from '../../board/types';
import { command, CommandError } from '../../http/command';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert } from '../../ui/controls';

interface Props {
    board: Board;
}

// The Kanban board of a space (#26, #27, BRD-01, BRD-03, BRD-04): a table of lanes and columns with
// the WIP limit in each column header, split columns with the sub-columns "in Arbeit" and "fertig",
// merged cells over several fields with their own WIP limit. Cards move by drag and drop or, without
// a mouse, with the card's "verschieben" button and a target. A move into a done column closes the
// GitLab issue; the server refuses a drop over a WIP limit and the page shows why.
export default function Show({ board }: Props) {
    const [error, setError] = useState<string | null>(null);
    const [choosing, setChoosing] = useState<number | null>(null);
    const [setup, setSetup] = useState(false);
    const [density, setDensity] = useState<Density>(() => densityOf(window.localStorage));
    const toggleDensity = () => {
        const next: Density = density === 'compact' ? 'normal' : 'compact';
        storeDensity(window.localStorage, next);
        setDensity(next);
    };
    const noRight = board.may_move ? null : t('board.noMoveRight');

    const move = async (id: number, target: Place & { position?: number }) => {
        setError(null);
        setChoosing(null);
        try {
            await command('POST', movePath(id), {
                column_id: target.column,
                part: target.part,
                lane_id: target.lane,
                ...(target.position === undefined ? {} : { position: target.position }),
            });
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        router.reload({ only: ['board'] });
    };

    // Each place is named as the "verschieben" list names it.
    const labels = new Map(
        placesOf(board).map((place) => [`${place.lane}:${place.column}:${place.part}`, place.label]),
    );
    const parts = (place: Omit<Place, 'part'>, split: boolean, list: BoardPart[], queue: boolean) =>
        list.map((part) => (
            <section
                key={part.key}
                aria-label={labels.get(`${place.lane}:${place.column}:${part.key}`) ?? part.label}
                onDragOver={(event) => {
                    if (board.may_move) event.preventDefault();
                }}
                onDrop={(event: DragEvent<HTMLElement>) => {
                    event.preventDefault();
                    const id = draggedCard(event.dataTransfer.getData(CARD_TYPE));
                    if (id !== null && board.may_move) void move(id, { ...place, part: part.key });
                }}
                className="flex grow flex-col gap-2 py-2"
            >
                {split && <h2 className="text-xs font-medium">{part.label}</h2>}
                {part.cards.length === 0 ? (
                    <p className="text-xs text-zinc-600 dark:text-zinc-400">{t('board.empty')}</p>
                ) : (
                    <ul className="flex flex-col gap-2">
                        {part.cards.map((card, index) => (
                            <Card
                                key={card.id}
                                card={card}
                                spot={queue ? { index, count: part.cards.length } : null}
                                onRank={(position) => void move(card.id, { ...place, part: part.key, position })}
                                onDropAt={(dropped, position) =>
                                    void move(dropped, { ...place, part: part.key, position })
                                }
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
        ));

    const several = board.lanes.length > 1;
    const field = 'w-56 min-w-56 border p-2 align-top';

    return (
        <Page title={t('board.title', { space: board.space.name })}>
            <ActionButton
                uiId="board.density"
                label={t('board.compact')}
                checked={density === 'compact'}
                onPress={toggleDensity}
                className="mb-4 rounded-md border border-zinc-400 px-3 py-1 aria-checked:bg-sky-100 dark:aria-checked:bg-sky-900"
            />
            {board.may_manage && (
                <ActionButton
                    uiId="board.setup"
                    label={t('board.setup.open')}
                    expanded={setup}
                    onPress={() => setSetup(!setup)}
                    className="mb-4 rounded-md border border-zinc-400 px-3 py-1 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                />
            )}
            {setup && (
                <Setup
                    space={board.space.id}
                    onSaved={() => {
                        setSetup(false);
                        router.reload({ only: ['board'] });
                    }}
                />
            )}
            {board.axis.length > 0 && (
                <p className="mb-2 text-sm">{t('board.axis', { fields: board.axis.join(' · ') })}</p>
            )}
            {error !== null && <Alert className="mb-4">{error}</Alert>}
            <div className="overflow-x-auto pb-2" tabIndex={0}>
                <table aria-label={t('board.columns')} className="text-left">
                    <thead>
                        <tr>
                            <th scope="col" className={several ? 'w-32 p-2 text-sm' : 'sr-only'}>
                                {t('board.lane')}
                            </th>
                            {board.columns.map((column) => (
                                <th
                                    key={column.id}
                                    scope="col"
                                    className={`${field} rounded-md bg-white font-semibold dark:bg-zinc-900 ${
                                        column.over ? 'border-red-700' : 'border-zinc-300 dark:border-zinc-700'
                                    }`}
                                >
                                    <span className="flex items-center justify-between gap-2">
                                        <span>{column.name}</span>
                                        <Wip wip={column.wip} over={column.over} />
                                    </span>
                                    {!column.selected && (
                                        <span className="block text-xs font-medium">{t('board.unselected')}</span>
                                    )}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody>
                        {board.lanes.map((lane, laneIndex) => (
                            <tr key={lane.id}>
                                <th scope="row" className={several ? 'p-2 align-top text-sm font-semibold' : 'sr-only'}>
                                    {lane.name}
                                    {lane.queue && (
                                        <span className="block text-xs font-medium">{t('board.queue')}</span>
                                    )}
                                    <span className="block text-xs font-medium">
                                        {t('board.laneCount', { count: String(lane.count) })}
                                    </span>
                                </th>
                                {lane.fields.map((spot, columnIndex) => {
                                    const column = board.columns[columnIndex];
                                    const cell = spot.cell === null ? undefined : board.cells[spot.cell];
                                    if (column === undefined) return null;
                                    if (cell === undefined)
                                        return (
                                            <td
                                                key={spot.column_id}
                                                className={`${field} rounded-md border-zinc-300 bg-white dark:border-zinc-700 dark:bg-zinc-900`}
                                            >
                                                {parts(
                                                    { lane: lane.id, column: column.id },
                                                    column.split,
                                                    spot.parts,
                                                    lane.queue,
                                                )}
                                            </td>
                                        );
                                    if (!isAnchor(cell, laneIndex, columnIndex)) return null;
                                    const name = cellLabel(board, cell);
                                    return (
                                        <td
                                            key={spot.column_id}
                                            rowSpan={cell.lanes[1] - cell.lanes[0] + 1}
                                            colSpan={cell.columns[1] - cell.columns[0] + 1}
                                            className={`${field} rounded-md bg-sky-50 dark:bg-sky-950 ${
                                                cell.over ? 'border-red-700' : 'border-sky-700 dark:border-sky-300'
                                            }`}
                                        >
                                            <h2 className="mb-2 flex items-center justify-between gap-2 text-sm font-semibold">
                                                <span>{t('board.cell', { name })}</span>
                                                <Wip wip={cell.wip} over={cell.over} />
                                            </h2>
                                            {parts(
                                                { lane: cell.lane_ids[0], column: cell.column_ids[0] },
                                                column.split,
                                                cell.parts,
                                                cell.queue,
                                            )}
                                        </td>
                                    );
                                })}
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
        </Page>
    );
}

function Wip({ wip, over }: { wip: string; over: boolean }) {
    return (
        <span
            className={`rounded px-2 py-0.5 text-xs font-medium ${
                over ? 'text-red-700 dark:text-red-300' : 'bg-zinc-200 dark:bg-zinc-700'
            }`}
        >
            {t('board.wip', { wip })}
            {over && <span className="sr-only"> {t('board.overWip')}</span>}
        </span>
    );
}

function Card({
    card,
    spot,
    onRank,
    onDropAt,
    compact,
    targets,
    noRight,
    onChoose,
    onMove,
}: {
    card: BoardCard;
    /** In a queue place: where the card stands; it can move up and down there. */
    spot: QueueSpot | null;
    onRank: (position: number) => void;
    onDropAt: (dropped: number, position: number) => void;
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
            onDrop={(event) => {
                // In a queue, a card dropped on another takes its place (BRD-02).
                const dropped = draggedCard(event.dataTransfer.getData(CARD_TYPE));
                if (spot === null || dropped === null || noRight !== null) return;
                event.preventDefault();
                event.stopPropagation();
                onDropAt(dropped, spot.index);
            }}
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
                {spot !== null && <span>{t('board.rank', { rank: String(spot.index + 1) })}</span>}
                {!compact && card.checklist[1] > 0 && (
                    <span>
                        {t('board.checklist', { done: String(card.checklist[0]), total: String(card.checklist[1]) })}
                    </span>
                )}
                {card.blocked && (
                    <span className="font-semibold text-red-700 dark:text-red-300">{t('workItems.blocked')}</span>
                )}
                {!compact && card.sync_state === 'pending' && <span>{t('board.pending')}</span>}
                {card.copies > 1 && <span>{t('board.copies', { count: String(card.copies) })}</span>}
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
                    {spot !== null &&
                        ([-1, 1] as const).map((step) => {
                            const position = rankStep(spot, step);
                            return position === null ? null : (
                                <ActionButton
                                    key={step}
                                    uiId={step < 0 ? `board.rankUp:${card.id}` : `board.rankDown:${card.id}`}
                                    label={t(step < 0 ? 'board.rankUp' : 'board.rankDown', { ref: `WI-${card.id}` })}
                                    onPress={() => onRank(position)}
                                    className="rounded px-2 py-1 text-left text-xs hover:bg-zinc-100 dark:hover:bg-zinc-800"
                                />
                            );
                        })}
                    {targets.map((target) => (
                        <ActionButton
                            key={`${target.lane}:${target.column}:${target.part}`}
                            uiId={`board.target:${card.id}-${target.lane}-${target.column}-${target.part}`}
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
