import { describe, expect, it } from 'vitest';

import { accessText, type Lifecycle, lifecyclePath, type Practice, phaseLine, stateText } from './lifecycle';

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
            practices: [],
        };
        expect(phaseLine(loaded)).toBe('Phase 5 von 5: Betreiben (Service Management) · Status Aktiv');
    });

    it('says what the phase offers in words', () => {
        expect(accessText(practice('changes', null, 'write'))).toBe('wird geführt');
        expect(accessText(practice('reviews', null, 'not_offered'))).toBe('erst in einer späteren Phase');
        expect(accessText(practice('reviews', null, 'read_only'))).toBe('nur lesbar');
    });

    it('names the end of a service, and that nothing is due otherwise', () => {
        const retirement = practice('retirement', { open: 0, next_date: null });
        expect(stateText(retirement, 'Aktiv')).toBe('Nichts fällig.');
        expect(stateText(retirement, 'Abgekündigt')).toBe('Abgekündigt');
        expect(stateText(retirement, 'Außer Betrieb')).toBe('Außer Betrieb');
    });

    it('counts open records, and never calls a missing practice zero', () => {
        expect(stateText(practice('changes', { open: 3, next_date: null }), 'Aktiv')).toBe('3 offen');
        expect(stateText(practice('changes', null), 'Aktiv')).toBe('Noch nicht verfügbar.');
    });
});
