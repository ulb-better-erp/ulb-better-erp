import { describe, expect, it } from 'vitest';

import { partLabel, personName, roleName, stateLabel, statusPath, unnamedLabel, type RuleState } from './api';

const rule: RuleState = {
    rule_id: 1,
    role: null,
    artifact_type: 'TK',
    space_id: null,
    part: 'approve',
    letter: 'A',
    approval: null,
    holders: [],
    unnamed: 0,
};

describe('approval helpers', () => {
    it('names every part in RACI and in DACI', () => {
        for (const method of ['raci', 'daci'] as const) {
            const labels = (['do', 'approve', 'consult', 'inform'] as const).map((part) => partLabel(method, part));
            for (const label of labels) expect(label).not.toMatch(/^approvals\./);
            expect(new Set(labels).size).toBe(4);
        }
        expect(partLabel('raci', 'do')).not.toBe(partLabel('daci', 'do'));
    });

    it('names every state and hides what the viewer may not see', () => {
        for (const state of ['approved', 'done', 'open', 'wrote', 'involved'] as const) {
            expect(stateLabel(state)).not.toMatch(/^approvals\./);
        }
        expect(personName(null)).not.toBe('');
        expect(personName({ id: 3, name: null })).not.toBe('');
        expect(personName({ id: 3, name: 'Anna' })).toBe('Anna');
        expect(roleName(rule)).not.toBe('');
        expect(roleName({ ...rule, role: 'Leitung' })).toBe('Leitung');
    });

    it('counts the holders not named in singular and plural', () => {
        expect(unnamedLabel(1)).toBe('eine weitere Person');
        expect(unnamedLabel(3)).toBe('3 weitere Personen');
    });

    it('builds the path of a document', () => {
        expect(statusPath('TK-3')).toBe('/api/approvals/TK-3');
    });
});
