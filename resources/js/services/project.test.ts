import { describe, expect, it } from 'vitest';

import { draftNote, percent, projectPath } from './project';

describe('the project of a service draft', () => {
    it('names the path of a draft', () => {
        expect(projectPath(7)).toBe('/api/services/7/project');
    });

    it('rounds the share of done work items, none without any', () => {
        expect(percent({ done: 1, total: 3 })).toBe(33);
        expect(percent({ done: 2, total: 3 })).toBe(67);
        expect(percent({ done: 0, total: 0 })).toBeNull();
    });

    it('reads the draft note of the space page only when it is complete', () => {
        expect(draftNote(undefined)).toBeNull();
        expect(draftNote({ service_draft: null })).toBeNull();
        expect(draftNote({ service_draft: { id: 'x', name: 'A' } })).toBeNull();
        const note = { id: 1, service_id: 'SV-1', name: 'A', phase_label: 'Idee', segment_label: 'Service Creation' };
        expect(draftNote({ service_draft: note })).toEqual(note);
    });
});
