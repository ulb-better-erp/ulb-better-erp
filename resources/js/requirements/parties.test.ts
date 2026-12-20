import { describe, expect, it } from 'vitest';

import { type Party, partiesPath, withoutParty, withParty } from './types';

const anna: Party = { user_id: 1, name: 'Anna', role: 'product_owner' };
const eva: Party = { user_id: 2, name: 'Eva', role: 'stakeholder' };

describe('parties of a requirement', () => {
    it('have a path of their own', () => {
        expect(partiesPath(7)).toBe('/api/requirements/7/parties');
    });

    it('take a new stakeholder beside the others, never twice', () => {
        expect(withParty([anna, eva], 3, 'stakeholder').map((party) => party.user_id)).toEqual([1, 2, 3]);
        expect(withParty([anna, eva], 2, 'stakeholder').map((party) => party.user_id)).toEqual([1, 2]);
    });

    it('have one product owner: a new one replaces the old', () => {
        const parties = withParty([anna, eva], 3, 'product_owner');
        expect(parties.filter((party) => party.role === 'product_owner').map((party) => party.user_id)).toEqual([3]);
        expect(parties).toContainEqual(eva);
    });

    it('let a stakeholder also be the product owner', () => {
        expect(withParty([eva], 2, 'product_owner')).toHaveLength(2);
    });

    it('drop only the party removed', () => {
        expect(withoutParty([anna, eva, { ...eva, role: 'product_owner' }], eva)).toEqual([
            anna,
            { ...eva, role: 'product_owner' },
        ]);
    });
});
