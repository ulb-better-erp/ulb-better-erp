import { describe, expect, it } from 'vitest';

import { decidePath, listPath, parseCard, parseCards, shownValue } from './proposalApi';

const raw = {
    id: 4,
    command: 'work_items.store',
    description: 'Legt ein Arbeitspaket an.',
    input: { title: 'Katalog prüfen', count: 2 },
    state: 'pending',
    status: null,
    space_id: 3,
    mine: true,
    can_decide: true,
    can_reject: false,
    at: '2026-12-23 07:00:00',
    expires_at: 1_800_000_000,
};

describe('proposal cards api', () => {
    it('builds the paths', () => {
        expect(listPath(null)).toBe('/api/ai-agent/proposals');
        expect(listPath(3)).toBe('/api/ai-agent/proposals?space=3');
        expect(decidePath('confirm')).toBe('/api/ai-agent/proposals/confirm');
        expect(decidePath('reject')).toBe('/api/ai-agent/proposals/reject');
    });

    it('reads a card of the servers shape', () => {
        expect(parseCard(raw)).toEqual({
            id: 4,
            command: 'work_items.store',
            description: 'Legt ein Arbeitspaket an.',
            input: { title: 'Katalog prüfen', count: 2 },
            state: 'pending',
            status: null,
            mine: true,
            canDecide: true,
            canReject: false,
            expiresAt: 1_800_000_000,
        });
        expect(parseCard({ ...raw, state: 'failed', status: 422 })?.status).toBe(422);
        expect(parseCard({ ...raw, description: 3 })?.description).toBe('');
    });

    it('refuses a card of any other shape', () => {
        for (const broken of [
            null,
            { ...raw, id: 'x' },
            { ...raw, command: 4 },
            { ...raw, state: 'done' },
            { ...raw, state: 4 },
            { ...raw, input: null },
            { ...raw, input: [] },
            { ...raw, input: 'text' },
            { ...raw, mine: 'yes' },
            { ...raw, can_decide: 1 },
            { ...raw, can_reject: 'no' },
            { ...raw, expires_at: 'soon' },
        ])
            expect(parseCard(broken)).toBeNull();
    });

    it('drops cards of the wrong shape from a list', () => {
        expect(parseCards({ cards: [raw, { id: 'x' }] }).map((card) => card.id)).toEqual([4]);
        expect(parseCards({ cards: 'no' })).toEqual([]);
        expect(parseCards(null)).toEqual([]);
    });

    it('shows text as it is and anything else as JSON', () => {
        expect(shownValue('Katalog')).toBe('Katalog');
        expect(shownValue(2)).toBe('2');
        expect(shownValue({ a: [1] })).toBe('{"a":[1]}');
        expect(shownValue(false)).toBe('false');
    });
});
