import { describe, expect, it } from 'vitest';

import {
    checkInText,
    contributionChoices,
    itemIds,
    itemsText,
    keyResultText,
    measuresIn,
    numberText,
    periodChoices,
    releaseText,
    type KeyResult,
    type UnitOkr,
} from './types';

const unit = (id: number, depth: number, objectives: number[]): UnitOkr => ({
    id,
    name: `Einheit ${id}`,
    kind: 'Abteilung',
    depth,
    may_write: true,
    may_check_in: false,
    release: { state: 'pending', released_on: null, may_release: false },
    objectives: objectives.map((objective) => ({
        id: objective,
        reference: `OKR-${objective}`,
        title: `Ziel ${objective}`,
        description: '',
        contributes_to: null,
        key_results: [],
        measures: [],
        progress: 0,
    })),
});

const keyResult = (): KeyResult => ({
    id: 1,
    title: 'RDF',
    unit: '%',
    baseline: 0,
    target: 80,
    current: null,
    progress: 0,
    last_on: null,
    change: null,
    stale: true,
    note: '',
    check_ins: 0,
});

describe('okr texts', () => {
    // req: STR-06.1
    it('names the release state', () => {
        expect(releaseText({ state: 'pending', released_on: null, may_release: false })).toBe('Noch nicht freigegeben');
        expect(releaseText({ state: 'released', released_on: '2027-01-15', may_release: false })).toBe(
            'Freigegeben am 2027-01-15',
        );
        expect(releaseText({ state: 'strategy', released_on: null, may_release: false })).toBe(
            'Strategie, braucht keine Freigabe',
        );
    });

    // req: STR-01.1
    it('writes key results in words', () => {
        const result = keyResult();
        expect(keyResultText(result)).toBe('0 → 80 %, noch kein Stand');
        expect(keyResultText({ ...result, current: 20.5 })).toBe('0 → 80 %, erreicht 20,5 %');
        expect(keyResultText({ ...result, unit: '', current: 3 })).toBe('0 → 80, erreicht 3');
        expect(numberText(1234.5678)).toBe('1.234,568');
    });

    it('offers the year, its halves and the next year', () => {
        expect(periodChoices('2027-Q3').map((choice) => choice.key)).toEqual(['2027', '2027-H1', '2027-H2', '2028']);
        expect(periodChoices('2027')[1]?.label).toBe('1. Halbjahr 2027');
    });

    // req: STR-03.1
    it('offers only objectives of the units above', () => {
        const units = [unit(1, 0, [10]), unit(2, 1, [20]), unit(3, 2, [30]), unit(4, 2, [40]), unit(5, 1, [50])];
        expect(contributionChoices(units, units[3] as UnitOkr).map((objective) => objective.id)).toEqual([20, 10]);
        expect(contributionChoices(units, units[4] as UnitOkr).map((objective) => objective.id)).toEqual([10]);
        expect(contributionChoices(units, units[0] as UnitOkr)).toEqual([]);
    });

    // req: STR-08.1
    it('tells the latest check-in and its change', () => {
        expect(checkInText(keyResult())).toBe('Noch kein Check-in');
        const once = { ...keyResult(), last_on: '2027-03-01', current: 20 };
        expect(checkInText(once)).toBe('Erster Check-in am 2027-03-01');
        expect(checkInText({ ...once, change: 5.5 })).toBe('Check-in am 2027-03-01, Änderung +5,5 %');
        expect(checkInText({ ...once, unit: '', change: -2 })).toBe('Check-in am 2027-03-01, Änderung -2');
    });

    // req: STR-09.1
    it('shows work items only as numbers and reads typed IDs', () => {
        expect(itemsText({ total: 0, open: 0, done: 0 })).toBe('Keine Work Items');
        expect(itemsText({ total: 3, open: 2, done: 1 })).toBe('3 Work Items: 2 offen, 1 erledigt');
        expect(itemIds(' wi-12, WI-13;WI-14\nWI-15 ')).toEqual(['WI-12', 'WI-13', 'WI-14', 'WI-15']);
        expect(itemIds('  ')).toEqual([]);
    });

    // req: STR-10.1
    it('sorts measures into the quarters of the roadmap', () => {
        const planned = unit(1, 0, [10, 11]);
        const measure = (id: number, quarter: string | null) => ({
            id,
            title: `M${id}`,
            description: '',
            quarter,
            items: { total: 0, open: 0, done: 0 },
        });
        planned.objectives[0]!.measures = [measure(1, '2027-Q1'), measure(2, null)];
        planned.objectives[1]!.measures = [measure(3, '2027-Q1')];
        expect(measuresIn(planned, '2027-Q1').map((entry) => [entry.objective.id, entry.measure.id])).toEqual([
            [10, 1],
            [11, 3],
        ]);
        expect(measuresIn(planned, null).map((entry) => entry.measure.id)).toEqual([2]);
        expect(measuresIn(planned, '2027-Q2')).toEqual([]);
    });
});
