import { describe, expect, it } from 'vitest';

import { formOf, metaPath, requestPath, shownValue, valuesOf, type MetaDefinition, type MetaView } from './types';

// Issue 338: the extra-information form round-trips what is stored, and never drops what the editor cannot see.

const definition: MetaDefinition = {
    name: 'catalog-entity-meta',
    label: 'Zusatzangaben',
    description: '',
    fields: [
        {
            key: 'confidentiality_code',
            label: 'Klasse',
            type: 'confidentiality',
            governs: 'entry',
            options: ['V1', 'V2'],
            required: true,
            default: 'V2',
        },
        { key: 'note', label: 'Notiz', type: 'text', max_length: null, required: false, default: null },
        { key: 'owning_unit', label: 'Team', type: 'org_unit', required: false, default: null },
        { key: 'stakeholders', label: 'Stakeholder', type: 'stakeholders', required: false, default: null },
    ],
};

const meta: MetaView = {
    definition,
    values: { confidentiality_code: 'V1', owning_unit: 7 },
    units: { '7': 'Team 1.1.1', '8': 'Team 1.1.2' },
    stakeholders: [
        { field: 'stakeholders', party: { kind: 'person', id: 3, name: 'Ben' }, role: 'Fach' },
        { field: 'stakeholders', party: { kind: 'person', id: null, name: null }, role: 'Geheim' },
        { field: 'stakeholders', party: { kind: 'unit', id: 8, name: 'Team 1.1.2' }, role: 'Betrieb' },
    ],
    problems: [],
    may_edit: true,
    pending: null,
};

describe('catalog extra information', () => {
    it('shows a unit by its name and an empty value as nothing', () => {
        const [klass, note, unit] = definition.fields;
        expect(shownValue(klass!, meta)).toBe('V1');
        expect(shownValue(note!, meta)).toBeNull();
        expect(shownValue(unit!, meta)).toBe('Team 1.1.1');
    });

    it('fills the form from what is stored, without persons the editor does not see', () => {
        const form = formOf(meta);
        expect(form.scalars).toEqual({ confidentiality_code: 'V1', note: '', owning_unit: '7' });
        expect(form.rows.stakeholders).toEqual([
            { party: 'person:3', role: 'Fach' },
            { party: 'unit:8', role: 'Betrieb' },
        ]);
    });

    it('sends what the form holds: numbers for units and parties, nothing for empty fields or unchosen rows', () => {
        const form = formOf(meta);
        form.rows.stakeholders!.push({ party: '', role: 'offen' });
        form.scalars.note = '  ';
        expect(valuesOf(definition, form)).toEqual({
            confidentiality_code: 'V1',
            owning_unit: 7,
            stakeholders: [
                { person: 3, role: 'Fach' },
                { unit: 8, role: 'Betrieb' },
            ],
        });
        expect(valuesOf(definition, { scalars: {}, rows: {} })).toEqual({});
    });

    it('addresses the update of the entity', () => {
        expect(metaPath('component:default/opac')).toBe('/api/catalog/component/default/opac/meta');
    });
});

describe('a waiting class change (CLS-01.7)', () => {
    it('is approved and withdrawn beside the extra information', () => {
        expect(requestPath('component:default/opac', true)).toBe('/api/catalog/component/default/opac/meta/approve');
        expect(requestPath('component:default/opac', false)).toBe('/api/catalog/component/default/opac/meta/request');
    });
});
