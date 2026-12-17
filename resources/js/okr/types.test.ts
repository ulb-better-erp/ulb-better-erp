import { describe, expect, it } from 'vitest';

import { contributionChoices, keyResultText, numberText, periodChoices, releaseText, type UnitOkr } from './types';

const unit = (id: number, depth: number, objectives: number[]): UnitOkr => ({
    id,
    name: `Einheit ${id}`,
    kind: 'Abteilung',
    depth,
    may_write: true,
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
        const result = { id: 1, title: 'RDF', unit: '%', baseline: 0, target: 80, current: null, progress: 0 };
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
});
