import { describe, expect, it } from 'vitest';

import { cellLabel, draggedCard, isAnchor, movePath, partLabel, placeOf, rankStep, targetsOf } from './moves';
import type { Board, BoardColumn, BoardPart } from './types';

function card(id: number) {
    return {
        id,
        title: `Karte ${id}`,
        state: 'opened',
        sync_state: 'synced',
        blocked: false,
        checklist: [0, 0] as [number, number],
        copies: 1,
    };
}

function column(id: number, name: string, split: boolean, done = false): BoardColumn {
    const parts = split
        ? [
              { key: 'doing' as const, label: 'in Arbeit' },
              { key: 'done' as const, label: 'fertig' },
          ]
        : [{ key: 'doing' as const, label: 'in Arbeit' }];
    return {
        id,
        name,
        wip_limit: null,
        split,
        done,
        count: 0,
        wip: '0',
        over: false,
        parts,
        derived: false,
        selected: true,
    };
}

function parts(split: boolean, doing: number[] = [], done: number[] = []): BoardPart[] {
    const first: BoardPart = { key: 'doing', label: 'in Arbeit', cards: doing.map(card) };
    return split ? [first, { key: 'done', label: 'fertig', cards: done.map(card) }] : [first];
}

const columns = [column(10, 'Bereit', false), column(11, 'In Arbeit', true), column(12, 'Erledigt', false, true)];

const single: Board = {
    space: { id: 1, name: 'Web' },
    version: 1,
    definition_version: 0,
    axis: [],
    may_move: true,
    may_manage: false,
    columns,
    cells: [],
    lanes: [
        {
            id: 20,
            name: 'Alle Karten',
            queue: false,
            count: 2,
            fields: [
                { column_id: 10, cell: null, parts: parts(false, [1]) },
                { column_id: 11, cell: null, parts: parts(true, [], [2]) },
                { column_id: 12, cell: null, parts: parts(false) },
            ],
        },
    ],
};

// Lane "Dringend" with the cell "Eilt" over "Bereit" and "In Arbeit"; "Erledigt" merged over both lanes.
const merged: Board = {
    ...single,
    lanes: [
        { ...single.lanes[0], fields: single.lanes[0].fields.map((f, i) => (i === 2 ? { ...f, cell: 1 } : f)) },
        {
            id: 21,
            name: 'Dringend',
            queue: true,
            count: 1,
            fields: [
                { column_id: 10, cell: 0, parts: parts(false) },
                { column_id: 11, cell: 0, parts: parts(true) },
                { column_id: 12, cell: 1, parts: parts(false) },
            ],
        },
    ],
    cells: [
        {
            id: 1,
            name: 'Eilt',
            queue: true,
            lanes: [1, 1],
            columns: [0, 1],
            lane_ids: [21, 21],
            column_ids: [10, 11],
            wip_limit: 2,
            count: 1,
            wip: '1 von 2',
            over: false,
            parts: parts(false, [3]),
        },
        {
            id: 2,
            name: '',
            queue: false,
            lanes: [0, 1],
            columns: [2, 2],
            lane_ids: [20, 21],
            column_ids: [12, 12],
            wip_limit: null,
            count: 0,
            wip: '0',
            over: false,
            parts: parts(false),
        },
    ],
};

describe('moving cards on the board (#26)', () => {
    it('names a part of a split column with the column, a plain column by its name', () => {
        expect(partLabel(columns[1], { label: 'fertig' })).toBe('In Arbeit · fertig');
        expect(partLabel(columns[0], { label: 'in Arbeit' })).toBe('Bereit');
    });

    it('finds where a card stands', () => {
        expect(placeOf(single, 2)).toEqual({ lane: 20, column: 11, part: 'done' });
        expect(placeOf(single, 99)).toBeNull();
    });

    it('offers every other place in board order', () => {
        expect(targetsOf(single, 2).map((target) => target.label)).toEqual([
            'Bereit',
            'In Arbeit · in Arbeit',
            'Erledigt',
        ]);
        expect(targetsOf(single, 1)).toHaveLength(3);
        expect(targetsOf(single, 99)).toHaveLength(4);
    });

    it('moves through the command of the card', () => {
        expect(movePath(405)).toBe('/api/board/cards/405/move');
    });

    it('reads only a card number from drag data', () => {
        expect(draggedCard('405')).toBe(405);
        for (const raw of ['', '0', '-1', '4.5', 'abc']) expect(draggedCard(raw)).toBeNull();
    });
});

describe('lanes and merged cells (#27)', () => {
    it('offers a merged cell once, at its first lane and column, with the lane in front', () => {
        expect(targetsOf(merged, 99).map((target) => target.label)).toEqual([
            'Alle Karten · Bereit',
            'Alle Karten · In Arbeit · in Arbeit',
            'Alle Karten · In Arbeit · fertig',
            'Alle Karten–Dringend · Erledigt',
            'Dringend · Eilt',
        ]);
        expect(targetsOf(merged, 99).at(-1)).toMatchObject({ lane: 21, column: 10, part: 'doing' });
    });

    it('finds a card in a merged cell at the cell', () => {
        expect(placeOf(merged, 3)).toEqual({ lane: 21, column: 10, part: 'doing' });
        expect(targetsOf(merged, 3)).toHaveLength(4);
    });

    it('names an unnamed cell by its columns and draws it at its first field', () => {
        expect(cellLabel(merged, merged.cells[1])).toBe('Erledigt');
        expect(cellLabel(merged, { ...merged.cells[0], name: '' })).toBe('Bereit–In Arbeit');
        expect(isAnchor(merged.cells[1], 0, 2)).toBe(true);
        expect(isAnchor(merged.cells[1], 1, 2)).toBe(false);
    });
});

describe('priority queue lanes (#28)', () => {
    it('moves a card one place up or down, never past the edge', () => {
        expect(rankStep({ index: 1, count: 3 }, -1)).toBe(0);
        expect(rankStep({ index: 1, count: 3 }, 1)).toBe(2);
        expect(rankStep({ index: 0, count: 3 }, -1)).toBeNull();
        expect(rankStep({ index: 2, count: 3 }, 1)).toBeNull();
        expect(rankStep({ index: 0, count: 1 }, 1)).toBeNull();
    });
});
