import { describe, expect, it } from 'vitest';

import {
    accessText,
    type Lifecycle,
    lifecyclePath,
    type OverviewRow,
    overviewCount,
    type Practice,
    phaseLine,
    stateText,
} from './lifecycle';

const practice = (key: string, count: Practice['count'], access: Practice['access'] = 'write'): Practice => ({
    key,
    label: key,
    fitsm: 'Change Management (CHM)',
    access,
    count,
});

describe('the lifecycle of a service', () => {
    it('names the path of a service', () => {
        expect(lifecyclePath(7)).toBe('/api/services/7/practices');
    });

    it('writes the phase with number, name and group', () => {
        const loaded: Lifecycle = {
            phase: 5,
            phase_label: 'Betreiben',
            segment_label: 'Service Management',
            status: 'Aktiv',
            retirement: null,
            practices: [],
        };
        expect(phaseLine(loaded)).toBe('Phase 5 von 5: Betreiben (Service Management) · Status Aktiv');
    });

    it('says what the phase offers in words', () => {
        expect(accessText(practice('changes', null, 'write'))).toBe('wird geführt');
        expect(accessText(practice('reviews', null, 'not_offered'))).toBe('erst in einer späteren Phase');
        expect(accessText(practice('reviews', null, 'read_only'))).toBe('nur lesbar');
    });

    it('names the end of a service by its retirement, and that nothing is due otherwise', () => {
        const retirement = practice('retirement', { open: 0, next_date: null });
        expect(stateText(retirement, { retirement: null, status: 'Aktiv' })).toBe('Nichts fällig.');
        expect(stateText(retirement, { retirement: 'announced', status: 'Abgekündigt' })).toBe('Abgekündigt');
        expect(stateText(retirement, { retirement: 'retired', status: 'Außer Betrieb' })).toBe('Außer Betrieb');
        // The status label may change; the retirement decides.
        expect(stateText(retirement, { retirement: 'retired', status: 'Eingestellt' })).toBe('Eingestellt');
        expect(stateText(retirement, { retirement: null, status: 'Abgekündigt' })).toBe('Nichts fällig.');
    });

    it('counts open records, and never calls a missing practice zero', () => {
        const active = { retirement: null, status: 'Aktiv' };
        expect(stateText(practice('changes', { open: 3, next_date: null }), active)).toBe('3 offen');
        expect(stateText(practice('changes', null), active)).toBe('Noch nicht verfügbar.');
    });
});

describe('the lifecycle overview', () => {
    const row = (counts: OverviewRow['counts']): OverviewRow => ({
        id: 1,
        service_id: 'SV-1',
        name: 'Fernleihe',
        phase_number: 5,
        phase_label: 'Betreiben',
        status: 'Aktiv',
        counts,
    });

    it('never calls a practice that is not built zero', () => {
        const none = row({ changes: null, problems: null, reviews: null });
        for (const key of ['changes', 'problems', 'reviews'] as const) {
            expect(overviewCount(none, key)).toBe('Noch nicht verfügbar.');
        }
    });

    it('shows open counts and the date of the next review', () => {
        const built = row({
            changes: { open: 2, next_date: null },
            problems: { open: 0, next_date: null },
            reviews: { open: 0, next_date: '2027-03-01' },
        });
        expect(overviewCount(built, 'changes')).toBe('2');
        expect(overviewCount(built, 'problems')).toBe('0');
        expect(overviewCount(built, 'reviews')).toBe('01.03.2027');
        expect(overviewCount(row({ ...built.counts, reviews: { open: 0, next_date: null } }), 'reviews')).toBe(
            'kein Review geplant',
        );
    });
});
