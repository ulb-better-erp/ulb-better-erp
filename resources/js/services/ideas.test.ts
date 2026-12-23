import { describe, expect, it } from 'vitest';

import { type Idea, ideaSection, withIdea } from './ideas';
import { removable } from './parties';

const idea = (id: number, name: string): Idea => ({
    id,
    service_id: `SV-${id}`,
    name,
    short_description: 'Eine Idee.',
    phase_label: 'Idee',
    segment_label: 'Entstehung',
});

describe('service ideas on the portal', () => {
    it('reads the section only while the service catalog fills it', () => {
        expect(ideaSection(undefined)).toBeNull();
        expect(ideaSection({})).toBeNull();
        expect(ideaSection({ service_ideas: null })).toBeNull();
        expect(ideaSection({ service_ideas: { intakes: [] } })).toBeNull();
        expect(ideaSection({ service_ideas: { intakes: [], ideas: 'x' } })).toBeNull();
        expect(ideaSection({ service_ideas: { intakes: [], ideas: [] } })).toEqual({ intakes: [], ideas: [] });
    });

    it('puts a new idea first, once', () => {
        const ideas = [idea(2, 'B'), idea(1, 'A')];
        expect(withIdea(ideas, idea(3, 'C')).map((one) => one.id)).toEqual([3, 2, 1]);
        expect(withIdea(ideas, idea(2, 'B2')).map((one) => one.name)).toEqual(['B2', 'A']);
    });

    it('never offers to take a stakeholder or the product owner away', () => {
        expect(removable({ role: 'stakeholder' })).toBe(false);
        expect(removable({ role: 'product_owner' })).toBe(false);
        expect(removable({ role: 'project_lead' })).toBe(true);
        expect(removable({ role: 'expert' })).toBe(true);
    });
});
