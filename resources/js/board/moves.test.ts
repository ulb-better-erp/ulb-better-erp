import { describe, expect, it } from 'vitest';

import { draggedCard, movePath, partLabel, placeOf, targetsOf } from './moves';
import type { Board } from './types';

const board: Board = {
    space: { id: 1, name: 'Web' },
    version: 1,
    may_move: true,
    may_manage: false,
    columns: [
        {
            id: 10,
            name: 'Bereit',
            wip_limit: null,
            split: false,
            done: false,
            count: 1,
            wip: '1',
            over: false,
            parts: [{ key: 'doing', label: 'in Arbeit', cards: [card(1)] }],
        },
        {
            id: 11,
            name: 'In Arbeit',
            wip_limit: 3,
            split: true,
            done: false,
            count: 1,
            wip: '1 von 3',
            over: false,
            parts: [
                { key: 'doing', label: 'in Arbeit', cards: [] },
                { key: 'done', label: 'fertig', cards: [card(2)] },
            ],
        },
        {
            id: 12,
            name: 'Erledigt',
            wip_limit: null,
            split: false,
            done: true,
            count: 0,
            wip: '0',
            over: false,
            parts: [{ key: 'doing', label: 'in Arbeit', cards: [] }],
        },
    ],
};

function card(id: number) {
    return {
        id,
        title: `Karte ${id}`,
        state: 'opened',
        sync_state: 'synced',
        blocked: false,
        checklist: [0, 0] as [number, number],
    };
}

describe('moving cards on the board (#26)', () => {
    // req: BRD-03.1
    it('names a part of a split column with the column, a plain column by its name', () => {
        expect(partLabel(board.columns[1], board.columns[1].parts[1])).toBe('In Arbeit · fertig');
        expect(partLabel(board.columns[0], board.columns[0].parts[0])).toBe('Bereit');
    });

    it('finds where a card stands', () => {
        expect(placeOf(board, 2)).toEqual({ column: 11, part: 'done' });
        expect(placeOf(board, 99)).toBeNull();
    });

    it('offers every other place in board order', () => {
        expect(targetsOf(board, 2).map((target) => target.label)).toEqual([
            'Bereit',
            'In Arbeit · in Arbeit',
            'Erledigt',
        ]);
        expect(targetsOf(board, 1)).toHaveLength(3);
        expect(targetsOf(board, 99)).toHaveLength(4);
    });

    it('moves through the command of the card', () => {
        expect(movePath(405)).toBe('/api/board/cards/405/move');
    });

    it('reads only a card number from drag data', () => {
        expect(draggedCard('405')).toBe(405);
        for (const raw of ['', '0', '-1', '4.5', 'abc']) expect(draggedCard(raw)).toBeNull();
    });
});
