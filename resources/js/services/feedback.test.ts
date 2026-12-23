import { describe, expect, it } from 'vitest';

import { answered, askedSection, dayAfter, feedbackPath, germanDate } from './feedback';

describe('service feedback helpers', () => {
    it('reads the portal section', () => {
        expect(askedSection(undefined)).toBeNull();
        expect(askedSection({ service_feedback: null })).toBeNull();
        expect(askedSection({ service_feedback: { questions: 'x' } })).toBeNull();
        expect(askedSection({ service_feedback: { questions: [] } })).toEqual([]);
    });

    it('offers a deadline days ahead, across months and years', () => {
        expect(dayAfter(new Date(2026, 11, 22), 14)).toBe('2027-01-05');
        expect(dayAfter(new Date(2028, 1, 20), 9)).toBe('2028-02-29');
        expect(dayAfter(new Date(2026, 0, 1), 0)).toBe('2026-01-01');
    });

    it('writes a date the German way', () => {
        expect(germanDate('2027-01-05')).toBe('05.01.2027');
        expect(germanDate('morgen')).toBe('morgen');
    });

    it('counts answers and builds the path', () => {
        const request = {
            id: 1,
            question: 'Q',
            due_on: '2027-01-05',
            open: true,
            answers: [
                { user_id: 1, name: 'A', answer: 'Ja' },
                { user_id: 2, name: 'B', answer: null },
            ],
        };
        expect(answered(request)).toBe(1);
        expect(feedbackPath(7)).toBe('/api/services/7/feedback');
    });
});
