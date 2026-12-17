import type { Board, BoardColumn, BoardPart } from './types';

/** Where a card can go: a column and one of its parts. */
export interface Target {
    column: number;
    part: BoardPart['key'];
    /** `In Arbeit`, or `In Arbeit · fertig` for a part of a split column. */
    label: string;
}

/** The name of a part as the board writes it. */
export function partLabel(column: BoardColumn, part: BoardPart): string {
    return column.split ? `${column.name} · ${part.label}` : column.name;
}

/** Where the card `id` stands now, `null` when it is not on the board. */
export function placeOf(board: Board, id: number): Omit<Target, 'label'> | null {
    for (const column of board.columns) {
        for (const part of column.parts) {
            if (part.cards.some((card) => card.id === id)) return { column: column.id, part: part.key };
        }
    }
    return null;
}

/** Every place the card `id` can be moved to, in board order, without the place it stands in. */
export function targetsOf(board: Board, id: number): Target[] {
    const here = placeOf(board, id);
    return board.columns.flatMap((column) =>
        column.parts
            .filter((part) => !(here?.column === column.id && here.part === part.key))
            .map((part) => ({ column: column.id, part: part.key, label: partLabel(column, part) })),
    );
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
