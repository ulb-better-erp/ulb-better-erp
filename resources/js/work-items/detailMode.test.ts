import { describe, expect, it } from 'vitest';

import { memoryStore } from '../shell/storage';
import {
    base64OfDataUrl,
    DETAIL_MODE_KEY,
    DETAIL_MODES,
    detailModeOf,
    fullPagePath,
    storeDetailMode,
} from './detailMode';

describe('detail mode of work item cards (WI-11)', () => {
    it('offers quick view, docked and full page, in this order', () => {
        expect(DETAIL_MODES).toEqual(['quick', 'docked', 'full']);
    });

    it('starts with the short info as a dialog', () => {
        expect(detailModeOf(memoryStore())).toBe('quick');
        expect(detailModeOf(undefined)).toBe('quick');
    });

    // req: WI-08.1
    it('remembers every mode', () => {
        for (const mode of DETAIL_MODES) {
            const store = memoryStore();
            storeDetailMode(store, mode);
            expect(store.getItem(DETAIL_MODE_KEY)).toBe(mode);
            expect(detailModeOf(store)).toBe(mode);
        }
    });

    it('falls back to the dialog for an unknown stored value', () => {
        expect(detailModeOf(memoryStore({ [DETAIL_MODE_KEY]: 'sidebar' }))).toBe('quick');
        expect(detailModeOf(memoryStore({ [DETAIL_MODE_KEY]: '' }))).toBe('quick');
    });

    it('survives blocked storage', () => {
        const blocked = {
            getItem: () => {
                throw new Error('blocked');
            },
            setItem: () => {
                throw new Error('blocked');
            },
        };
        expect(() => storeDetailMode(blocked, 'full')).not.toThrow();
        expect(detailModeOf(blocked)).toBe('quick');
    });
});

describe('paths and upload', () => {
    it('opens the full page of a work item by its number', () => {
        expect(fullPagePath(405)).toBe('/work-items/405');
    });

    it('takes the base64 part of a data URL', () => {
        expect(base64OfDataUrl('data:text/plain;base64,SGFsbG8=')).toBe('SGFsbG8=');
        expect(base64OfDataUrl('data:,')).toBe('');
        expect(base64OfDataUrl('no comma')).toBe('');
    });
});
