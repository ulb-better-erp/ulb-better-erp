import { describe, expect, it } from 'vitest';

import { duration } from './duration';

describe('durations of the flow (WI-07)', () => {
    it('shows minutes, hours and days, the two largest parts', () => {
        expect(duration(0)).toBe('0 Min.');
        expect(duration(59_999)).toBe('0 Min.');
        expect(duration(45 * 60_000)).toBe('45 Min.');
        expect(duration(3 * 3_600_000)).toBe('3 Std.');
        expect(duration(3 * 3_600_000 + 5 * 60_000)).toBe('3 Std. 5 Min.');
        expect(duration(2 * 86_400_000)).toBe('2 T.');
        expect(duration(2 * 86_400_000 + 4 * 3_600_000 + 7 * 60_000)).toBe('2 T. 4 Std.');
    });

    it('never shows a negative time', () => {
        expect(duration(-5_000)).toBe('0 Min.');
    });
});
