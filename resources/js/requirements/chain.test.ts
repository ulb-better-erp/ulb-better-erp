import { describe, expect, it } from 'vitest';

import { chainPath, workItemNumber } from './types';

describe('the chain of a requirement', () => {
    it('names the path of a requirement chain', () => {
        expect(chainPath(12)).toBe('/api/requirements/12/chain');
    });

    it('reads a work item typed with or without its prefix', () => {
        expect(workItemNumber('WI-12')).toBe(12);
        expect(workItemNumber(' wi-7 ')).toBe(7);
        expect(workItemNumber('42')).toBe(42);
        expect(workItemNumber('WI-0')).toBeNull();
        expect(workItemNumber('REQ-3')).toBeNull();
        expect(workItemNumber('')).toBeNull();
        expect(workItemNumber('12a')).toBeNull();
    });
});
