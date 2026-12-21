import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

import { KINDS, cellNumber, cellText, draw, niceTicks, type Answer, type ChartSpec } from './chart';

/** The spec examples of the bundle crate (#413): the valid ones are drawn here. */
const FIXTURES = join(import.meta.dirname, '../../../crates/bundles/bi-platform/fixtures/specs');

interface TileQuery {
    measures?: string[];
    dimensions?: string[];
    time?: { grain?: string };
}
interface Tile {
    id: string;
    query: TileQuery;
    chart: ChartSpec;
}

const VALUES: Record<string, string[]> = {
    time: ['2026-10-05', '2026-10-12', '2026-10-19'],
    channel: ['Mail', 'Portal'],
    state: ['offen', 'gelöst'],
};

/** Rows for every combination of the query's time and dimensions, with measures counting up. */
function rowsOf(query: TileQuery): Answer {
    const groups = [...(query.time?.grain ? ['time'] : []), ...(query.dimensions ?? [])];
    const measures = query.measures ?? [];
    let rows: Record<string, unknown>[] = [{}];
    for (const group of groups) {
        rows = rows.flatMap((row) => (VALUES[group] ?? ['a', 'b']).map((value) => ({ ...row, [group]: value })));
    }
    rows = rows.map((row, index) =>
        Object.fromEntries([...Object.entries(row), ...measures.map((name, at) => [name, (index + 1) * (at + 2)])]),
    );
    return { columns: [...groups, ...measures], rows, truncated: false };
}

function validTiles(): [string, Tile][] {
    return readdirSync(FIXTURES)
        .filter((name) => name.endsWith('.json'))
        .sort()
        .flatMap((name) => {
            const fixture = JSON.parse(readFileSync(join(FIXTURES, name), 'utf8')) as {
                expect: string[];
                spec: { tiles: Tile[] };
            };
            return fixture.expect.length === 0 ? fixture.spec.tiles.map((tile) => [name, tile] as [string, Tile]) : [];
        });
}

describe('every chart kind draws from a fixture spec (#414)', () => {
    const tiles = validTiles();

    it('has a valid fixture for every kind', () => {
        expect(new Set(tiles.map(([, tile]) => tile.chart.kind))).toEqual(new Set(KINDS));
    });

    it.each(tiles.map(([name, tile]) => [name, tile] as const))('%s', (_, tile) => {
        const drawing = draw(tile.chart, rowsOf(tile.query));
        expect(drawing.type).not.toBe('empty');
        expect(drawing).toMatchSnapshot();
    });

    it('draws nothing without rows, except a table with its head', () => {
        for (const kind of KINDS) {
            const drawing = draw({ kind, x: 'a', y: 'b', color: 'c' }, { columns: ['a'], rows: [], truncated: false });
            expect(drawing).toEqual(kind === 'table' ? { type: 'table', columns: ['a'], rows: [] } : { type: 'empty' });
        }
    });
});

describe('values of the rows stay values', () => {
    it('shows numbers in German notation and anything else as text', () => {
        expect(cellText(1234.5)).toBe('1.234,5');
        expect(cellText(null)).toBe('–');
        expect(cellText('<script>')).toBe('<script>');
        expect(cellText({ a: 1 })).toBe('{"a":1}');
    });

    it('reads numbers and numeric text, nothing else', () => {
        expect(cellNumber('12.5')).toBe(12.5);
        expect(cellNumber(3)).toBe(3);
        expect([cellNumber('x'), cellNumber(''), cellNumber(Number.NaN), cellNumber(null)]).toEqual([
            null,
            null,
            null,
            null,
        ]);
    });

    it('labels a bar with its category and value, never as markup', () => {
        const drawing = draw(
            { kind: 'bar', x: 'state', y: 'tickets' },
            { columns: ['state', 'tickets'], rows: [{ state: '<img onerror=x>', tickets: '7' }], truncated: false },
        );
        expect(drawing.type === 'plot' && drawing.marks[0]).toMatchObject({
            shape: 'rect',
            label: '<img onerror=x>: 7',
        });
    });
});

describe('ticks', () => {
    it('covers the values with round steps and zero', () => {
        expect(niceTicks(0, 97)).toEqual([0, 20, 40, 60, 80, 100]);
        expect(niceTicks(-3, 4)).toEqual([-4, -2, 0, 2, 4]);
        expect(niceTicks(0, 0)).toEqual([0, 1]);
        expect(niceTicks(0.1, 0.42)).toEqual([0, 0.1, 0.2, 0.3, 0.4, 0.5]);
    });

    it('labels at most eight categories on the x axis', () => {
        const rows = Array.from({ length: 30 }, (_, index) => ({
            day: `2026-11-${String(index + 1).padStart(2, '0')}`,
            n: index,
        }));
        const drawing = draw({ kind: 'line', x: 'day', y: 'n' }, { columns: ['day', 'n'], rows, truncated: false });
        expect(drawing.type === 'plot' && drawing.xTicks.length).toBeLessThanOrEqual(8);
    });
});
