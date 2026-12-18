import { describe, expect, it } from 'vitest';

import { availabilityText, cadenceText, reportStateText, responseText, servicePath, spanText, tenths } from './types';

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

    // req: KPI-03.1
    it('says availability in percent and response time in ms or s', () => {
        expect(availabilityText(996)).toBe('99,6 %');
        expect(availabilityText(1000)).toBe('100 %');
        expect(responseText(350)).toBe('350 ms');
        expect(responseText(1200)).toBe('1,2 s');
        expect(responseText(1000)).toBe('1 s');
    });

    it('links a service by namespace and name', () => {
        expect(servicePath({ namespace: 'default', name: 'katalog suche', title: 'x', team: null })).toBe(
            '/service-metrics?service=default%2Fkatalog%20suche',
        );
    });
});

describe('metrics reports', () => {
    // req: KPI-05.1
    it('says whether a report is released', () => {
        const period = {
            period: '2027-H1',
            label: '1. Halbjahr 2027',
            state: 'pending' as const,
            report_id: null,
            released_on: null,
            may_release: false,
        };
        expect(reportStateText(period)).toBe('Noch nicht freigegeben');
        expect(reportStateText({ ...period, state: 'released', report_id: 3, released_on: '2027-07-02' })).toBe(
            'Freigegeben am 2027-07-02',
        );
    });
});
