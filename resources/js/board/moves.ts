import type { Board, BoardCell, BoardColumn, BoardPart, PartKey } from './types';

/** Where a card stands or can go: a lane, a column and one of its parts. */
export interface Place {
    lane: number;
    column: number;
    part: PartKey;
}

/** A place with its name for the "verschieben" list. */
export interface Target extends Place {
    /** `In Arbeit · fertig`, with the lane in front when the board has more than one. */
    label: string;
}

/** The name of a part as the board writes it. */
export function partLabel(column: BoardColumn, part: Pick<BoardPart, 'label'>): string {
    return column.split ? `${column.name} · ${part.label}` : column.name;
}

/** The name of a merged cell: its own, else its first and last column. */
export function cellLabel(board: Board, cell: BoardCell): string {
    if (cell.name !== '') return cell.name;
    const [first, last] = cell.columns.map((index) => board.columns[index]?.name ?? '');
    return first === last ? first : `${first}–${last}`;
}

/** Whether the field of lane `lane`, column `column` (indices) is where a merged cell is drawn. */
export function isAnchor(cell: BoardCell, lane: number, column: number): boolean {
    return cell.lanes[0] === lane && cell.columns[0] === column;
}

/** Every place of the board with its cards, in board order: fields, and each merged cell once. */
export function placesOf(board: Board): (Target & { cards: number[] })[] {
    const several = board.lanes.length > 1;
    return board.lanes.flatMap((lane, laneIndex) =>
        lane.fields.flatMap((field, columnIndex) => {
            const column = board.columns[columnIndex];
            const cell = field.cell === null ? null : board.cells[field.cell];
            if (
                column === undefined ||
                (cell !== null && cell !== undefined && !isAnchor(cell, laneIndex, columnIndex))
            )
                return [];
            const parts = cell?.parts ?? field.parts;
            const lanePrefix =
                cell && cell.lanes[0] !== cell.lanes[1]
                    ? `${lane.name}–${board.lanes[cell.lanes[1]]?.name ?? ''} · `
                    : `${lane.name} · `;
            return parts.map((part) => {
                const base = cell
                    ? column.split
                        ? `${cellLabel(board, cell)} · ${part.label}`
                        : cellLabel(board, cell)
                    : partLabel(column, part);
                return {
                    lane: lane.id,
                    column: column.id,
                    part: part.key,
                    label: several ? `${lanePrefix}${base}` : base,
                    cards: part.cards.map((card) => card.id),
                };
            });
        }),
    );
}

/** Where the card `id` stands now, `null` when it is not on the board. */
export function placeOf(board: Board, id: number): Place | null {
    const found = placesOf(board).find((place) => place.cards.includes(id));
    return found ? { lane: found.lane, column: found.column, part: found.part } : null;
}

/** Every place the card `id` can be moved to, in board order, without the place it stands in. */
export function targetsOf(board: Board, id: number): Target[] {
    return placesOf(board)
        .filter((place) => !place.cards.includes(id))
        .map(({ lane, column, part, label }) => ({ lane, column, part, label }));
}

/** Where a card stands in a queue place: its index and the number of cards there. */
export interface QueueSpot {
    index: number;
    count: number;
}

/** The position that moves a card one up (`-1`) or down (`1`) in its queue place, `null` at the edge. */
export function rankStep(spot: QueueSpot, step: -1 | 1): number | null {
    const next = spot.index + step;
    return next < 0 || next >= spot.count ? null : next;
}

/** The path of the command `board.cards.move`. */
export function movePath(id: number): string {
    return `/api/board/cards/${id}/move`;
}

/** The type of the drag data that carries a card's number. */
export const CARD_TYPE = 'application/x-ulb-board-card';

/** The card number in drag data, `null` for anything else. */
export function draggedCard(raw: string): number | null {
    const id = Number(raw);
    return Number.isInteger(id) && id > 0 ? id : null;
}
