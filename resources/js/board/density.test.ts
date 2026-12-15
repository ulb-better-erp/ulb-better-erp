import { describe, expect, it } from 'vitest';

import { memoryStore } from '../shell/storage';
import { DENSITY_KEY, densityOf, storeDensity } from './density';

describe('density of the board (#284)', () => {
    it('starts normal, also for an unknown value or without storage', () => {
        expect(densityOf(memoryStore())).toBe('normal');
        expect(densityOf(memoryStore({ [DENSITY_KEY]: 'dicht' }))).toBe('normal');
        expect(densityOf(undefined)).toBe('normal');
    });

    // req: BRD-04.3
    it('remembers both densities', () => {
        for (const density of ['compact', 'normal'] as const) {
            const store = memoryStore();
            storeDensity(store, density);
            expect(store.getItem(DENSITY_KEY)).toBe(density);
            expect(densityOf(store)).toBe(density);
        }
    });
});
