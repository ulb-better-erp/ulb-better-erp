import { describe, expect, it } from 'vitest';

import { cadenceText, servicePath, spanText, tenths } from './types';

// req: KPI-01.2
describe('metrics in words', () => {
    it('says how often a service deploys', () => {
        expect(cadenceText({ unit: 'per_day', count: 1 })).toBe('täglich');
        expect(cadenceText({ unit: 'per_day', count: 4 })).toBe('etwa 4-mal am Tag');
        expect(cadenceText({ unit: 'per_week', count: 1 })).toBe('etwa einmal pro Woche');
        expect(cadenceText({ unit: 'per_week', count: 2 })).toBe('etwa 2-mal pro Woche');
        expect(cadenceText({ unit: 'per_month', count: 1 })).toBe('etwa einmal im Monat');
        expect(cadenceText({ unit: 'per_month', count: 3 })).toBe('etwa 3-mal im Monat');
        expect(cadenceText({ unit: 'rarely' })).toBe('seltener als einmal im Monat');
    });

    it('says durations in minutes, hours or days with a decimal comma', () => {
        expect(spanText({ unit: 'minutes', value: 40 })).toBe('40 Min.');
        expect(spanText({ unit: 'hours_tenths', value: 25 })).toBe('2,5 Std.');
        expect(spanText({ unit: 'hours_tenths', value: 30 })).toBe('3 Std.');
        expect(spanText({ unit: 'days_tenths', value: 35 })).toBe('3,5 Tage');
        expect(tenths(7)).toBe('0,7');
    });

    it('links a service by namespace and name', () => {
        expect(servicePath({ namespace: 'default', name: 'katalog suche', title: 'x', team: null })).toBe(
            '/service-metrics?service=default%2Fkatalog%20suche',
        );
    });
});
