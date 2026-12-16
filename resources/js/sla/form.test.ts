import { describe, expect, it } from 'vitest';

import { EMPTY, apiPath, formOf, parseHolidays, parseTime, payloadOf, type Category } from './form';

// req: TKT-08.2
describe('category form', () => {
    it('reads times and holidays the way people type them', () => {
        expect([parseTime('8:00'), parseTime('08:30'), parseTime('24:00')]).toEqual([480, 510, 1440]);
        expect([parseTime('8'), parseTime('8:60'), parseTime('24:01'), parseTime('x')]).toEqual([
            null,
            null,
            null,
            null,
        ]);
        expect(parseHolidays('24.12.2026, 2026-12-25\n1.1.2027')).toEqual({
            dates: ['2026-12-24', '2026-12-25', '2027-01-01'],
        });
        expect(parseHolidays('31.02.2026')).toEqual({ bad: '31.02.2026' });
        expect(parseHolidays('morgen')).toEqual({ bad: 'morgen' });
        expect(parseHolidays(' ')).toEqual({ dates: [] });
    });

    it('sends the SLA in minutes with its service hours', () => {
        const form = { ...EMPTY, name: 'VPN', workflow: '3', hours: '1,5', holidays: '24.12.2026' };
        expect(payloadOf(form)).toEqual({
            body: {
                name: 'VPN',
                workflow_id: 3,
                sla: {
                    resolve_minutes: 90,
                    clock: {
                        kind: 'service_hours',
                        days: [1, 2, 3, 4, 5],
                        from: 480,
                        to: 960,
                        holidays: ['2026-12-24'],
                    },
                },
            },
        });
        expect(payloadOf({ ...form, clock: 'always', workflow: '' })).toEqual({
            body: { name: 'VPN', workflow_id: null, sla: { resolve_minutes: 90, clock: { kind: 'always' } } },
        });
        expect(payloadOf({ ...form, hours: '0' })).toEqual({ problem: 'hours' });
        expect(payloadOf({ ...form, from: '8' })).toEqual({ problem: 'time' });
        expect(payloadOf({ ...form, holidays: 'Heiligabend' })).toEqual({ problem: 'holiday', detail: 'Heiligabend' });
    });

    it('fills the form from a stored category', () => {
        const category: Category = {
            id: 2,
            name: 'Gast',
            workflow_id: null,
            workflow: null,
            sla: {
                resolve_minutes: 240,
                clock: {
                    kind: 'service_hours',
                    days: [6, 1, 2, 3, 4, 5],
                    from: 450,
                    to: 1020,
                    holidays: ['2026-12-24'],
                },
            },
            sla_text: '',
        };
        expect(formOf(category)).toEqual({
            name: 'Gast',
            workflow: '',
            hours: '4',
            clock: 'service_hours',
            days: 'six',
            from: '7:30',
            to: '17:00',
            holidays: '24.12.2026',
        });
        expect(formOf({ ...category, sla: { resolve_minutes: 45, clock: { kind: 'always' } } }).hours).toBe('0.75');
        expect(apiPath()).toBe('/api/sla-categories');
        expect(apiPath(4)).toBe('/api/sla-categories/4');
    });
});
