import { describe, expect, it } from 'vitest';

import { forecastText } from './measure';

describe('the forecast line of a measure (WI-09)', () => {
    it('names the slowest part, or says it is hidden, done or unknown', () => {
        expect(forecastText({ state: 'on', date: '2027-05-15', slowest: 'WI-7', missing: 0 })).toBe(
            'Prognose: 2027-05-15, bestimmt vom langsamsten Teil WI-7',
        );
        expect(forecastText({ state: 'on', date: '2027-05-15', slowest: null, missing: 0 })).toBe(
            'Prognose: 2027-05-15, bestimmt von einem Teil eines anderen Teams',
        );
        expect(forecastText({ state: 'done', date: null, slowest: null, missing: 0 })).toBe(
            'Prognose: alle Teile erledigt.',
        );
        expect(forecastText({ state: 'unknown', date: null, slowest: null, missing: 2 })).toBe(
            'Noch keine Prognose: 2 offene Teile ohne Tag.',
        );
    });
});
