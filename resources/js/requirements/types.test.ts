import { describe, expect, it } from 'vitest';

import { changedKeys, imageUrl, intakePath, nextKey, requirementPath, type Section, submitPath } from './types';

const section = (key: string): Section => ({ key, heading: '', text: 'x', images: [] });

describe('requirement helpers', () => {
    it('names the paths of a requirement and of an image', () => {
        expect(requirementPath(12)).toBe('/api/requirements/12');
        expect(imageUrl(3, 7)).toBe('/files/spaces/3/7');
    });

    it('names the paths of an intake and of a submission through it', () => {
        expect(intakePath(3)).toBe('/api/spaces/3/requirements/intake');
        expect(submitPath(5)).toBe('/api/requirement-intakes/5/requirements');
        expect(submitPath('5')).toBe('/api/requirement-intakes/5/requirements');
    });

    it('suggests the key after the last top-level section', () => {
        expect(nextKey([])).toBe('1');
        expect(nextKey([section('1'), section('2'), section('2.1')])).toBe('3');
        expect(nextKey([section('9')])).toBe('10');
    });

    // req: ANF-01.1
    it('names the sections a version added, changed and removed', () => {
        expect(changedKeys({ added: ['2.3'], changed: ['2.1', '2.2'], removed: [] })).toEqual({
            added: '2.3',
            changed: '2.1, 2.2',
            removed: '',
        });
    });
});
