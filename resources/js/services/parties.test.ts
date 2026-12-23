import { describe, expect, it } from 'vitest';

import { choiceOf, namingOf, type Party, partiesPath, withParty, withoutParty } from './parties';

const owner: Party = { user_id: 1, name: 'A', role: 'product_owner', point: null, label: 'Product Owner' };
const expert: Party = { user_id: 2, name: 'B', role: 'expert', point: 2, label: '' };

describe('the persons of a service draft', () => {
    it('names the path of a draft', () => {
        expect(partiesPath(7)).toBe('/api/services/7/parties');
    });

    it('replaces the one product owner and project lead, adds experts per point', () => {
        let parties = withParty([owner, expert], 3, 'product_owner');
        expect(parties.filter((party) => party.role === 'product_owner').map((party) => party.user_id)).toEqual([3]);
        parties = withParty(parties, 4, 'project_lead');
        parties = withParty(parties, 5, 'project_lead');
        expect(parties.filter((party) => party.role === 'project_lead').map((party) => party.user_id)).toEqual([5]);
        parties = withParty(parties, 6, 'expert-2');
        parties = withParty(parties, 2, 'expert-4');
        expect(namingOf(parties)).toEqual({
            product_owner: 3,
            project_lead: 5,
            experts: [
                { point: 2, accounts: [2, 6] },
                { point: 4, accounts: [2] },
            ],
        });
    });

    it('naming the same expert twice keeps one', () => {
        expect(withParty([expert], 2, 'expert-2')).toHaveLength(1);
    });

    it('takes one person out of one role only', () => {
        const both = withParty([owner, expert], 2, 'expert-3');
        expect(withoutParty(both, expert).map(choiceOf)).toEqual(['product_owner', 'expert-3']);
    });

    it('names nobody when nothing is named', () => {
        expect(namingOf([])).toEqual({ product_owner: null, project_lead: null, experts: [] });
    });
});
