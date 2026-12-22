import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

import {
    FORM_KINDS,
    dashboardPath,
    emptySpec,
    nextId,
    parseSpec,
    tileOf,
    withTile,
    withoutTile,
    type Tile,
    type TileForm,
} from './builder';
import { KINDS } from './chart';

const FIXTURES = join(import.meta.dirname, '../../../crates/bundles/bi-platform/fixtures/specs');

function fixtureTile(name: string): Tile {
    return (JSON.parse(readFileSync(join(FIXTURES, name), 'utf8')) as { spec: { tiles: Tile[] } }).spec.tiles[0]!;
}

const form = (kind: TileForm['kind'], parts: Partial<TileForm> = {}): TileForm => ({
    title: 'Kachel',
    model: 'opac_tickets_per_day',
    measure: 'tickets',
    dimension: '',
    grain: '',
    kind,
    ...parts,
});

describe('the builder writes the spec the validator accepts (#414, BI-12)', () => {
    it.each([
        ['01-kpi-valid.json', form('kpi')],
        ['02-line-by-week-valid.json', form('line', { dimension: 'channel', grain: 'week' })],
        ['18-pie.json', form('pie', { dimension: 'channel' })],
        ['22-bar-valid.json', form('bar', { dimension: 'state' })],
        ['23-stacked-bar-valid.json', form('stacked_bar', { dimension: 'channel' })],
    ])('draws like the valid example %s', (name, tileForm) => {
        const expected = fixtureTile(name);
        const tile = tileOf(tileForm, 't1');
        expect(tile.chart.kind).toBe(expected.chart.kind);
        expect(tile.chart.y).toBe(expected.chart.y);
        if (tile.chart.kind !== 'stacked_bar') {
            expect(tile.chart).toEqual(expected.chart);
            expect(tile.query.dimensions).toEqual(expected.query.dimensions);
        }
        expect(tile.query.measures).toEqual(expected.query.measures);
    });

    it('offers every kind but scatter, which needs two measures', () => {
        expect([...FORM_KINDS, 'scatter'].sort()).toEqual([...KINDS].sort());
    });

    it('leaves out what a kind does not draw', () => {
        expect(tileOf(form('kpi', { dimension: 'channel', grain: 'week' }), 't1').query).toEqual({
            model: 'opac_tickets_per_day',
            measures: ['tickets'],
        });
        expect(tileOf(form('table', { measure: '' }), 't2')).toEqual({
            id: 't2',
            title: 'Kachel',
            query: { model: 'opac_tickets_per_day', measures: [] },
            chart: { kind: 'table' },
        });
        expect(tileOf(form('heatmap', { dimension: 'state', grain: 'month' }), 't1').chart).toEqual({
            kind: 'heatmap',
            x: 'time',
            y: 'state',
            color: 'tickets',
        });
    });
});

describe('tiles of a spec', () => {
    it('adds tiles with free ids and removes one', () => {
        let spec = withTile(emptySpec('Neu'), form('kpi'));
        spec = withTile(spec, form('line', { grain: 'week' }));
        expect(spec.tiles.map((tile) => tile.id)).toEqual(['t1', 't2']);
        spec = withoutTile(spec, 't1');
        expect(nextId(spec)).toBe('t1');
        expect(spec).toMatchObject({ spec: 'ulb-dashboard/1', title: 'Neu' });
    });

    it('reads the JSON panel only as an object', () => {
        expect(parseSpec('{"title":"x"}')).toEqual({ spec: { title: 'x' } });
        expect(parseSpec('[1]')).toEqual({ error: 'object' });
        expect(parseSpec('null')).toEqual({ error: 'object' });
        expect(parseSpec('{')).toEqual({ error: 'json' });
    });

    it('puts chosen filter values into the address, encoded', () => {
        expect(dashboardPath(4)).toBe('/bi/dashboards/4');
        expect(dashboardPath(4, { 'm.channel': 'Mail & Portal', 'm.state': '' })).toBe(
            '/bi/dashboards/4?m.channel=Mail+%26+Portal',
        );
    });
});
