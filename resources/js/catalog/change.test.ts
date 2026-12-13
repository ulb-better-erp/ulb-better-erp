import { describe, expect, it } from 'vitest';

import { changedFields, changePath, fieldLabel, formValue, suggestionsFor, tagsOf, type ChangeField } from './change';

// Issue 339: the change form sends only what was changed, so a field it does not understand is never rewritten.

const fields: ChangeField[] = [
    { path: 'metadata.title', shape: 'text', required: false, value: 'OPAC' },
    { path: 'metadata.description', shape: 'long_text', required: false, value: { $text: './README.md' } },
    { path: 'spec.owner', shape: 'ref', default_kind: 'group', kinds: ['group', 'user'], required: true, value: 'web' },
    {
        path: 'spec.dependsOn',
        shape: 'refs',
        default_kind: null,
        kinds: ['component', 'resource'],
        required: false,
        value: ['resource:index'],
    },
    { path: 'metadata.tags', shape: 'tags', required: false, value: null },
    { path: 'metadata.links', shape: 'links', required: false, value: [{ url: 'https://x.example', title: 3 }] },
];

describe('catalog change form', () => {
    it('fills the form from the stored values, unknown shapes as empty', () => {
        expect(fields.map(formValue)).toEqual([
            'OPAC',
            '',
            'web',
            ['resource:index'],
            [],
            [{ url: 'https://x.example', title: '' }],
        ]);
    });

    it('sends only the changed fields', () => {
        const values = Object.fromEntries(fields.map((field) => [field.path, formValue(field)]));
        expect(changedFields(fields, values)).toEqual({});
        values['metadata.title'] = 'OPAC der ULB';
        values['spec.dependsOn'] = ['resource:index', 'component:suche'];
        expect(changedFields(fields, values)).toEqual({
            'metadata.title': 'OPAC der ULB',
            'spec.dependsOn': ['resource:index', 'component:suche'],
        });
    });

    it('offers entities of the kinds a reference takes', () => {
        const suggestions = [
            { ref: 'component:default/opac', title: 'OPAC' },
            { ref: 'group:default/web', title: 'Web' },
            { ref: 'resource:default/index', title: 'Index' },
        ];
        expect(suggestionsFor(fields[2]!, suggestions).map((s) => s.ref)).toEqual(['group:default/web']);
        expect(suggestionsFor(fields[3]!, suggestions).map((s) => s.ref)).toEqual([
            'component:default/opac',
            'resource:default/index',
        ]);
        expect(suggestionsFor(fields[0]!, suggestions)).toEqual([]);
    });

    it('splits tags and names fields and the address', () => {
        expect(tagsOf(' katalog, suche  web ')).toEqual(['katalog', 'suche', 'web']);
        expect(fieldLabel('spec.owner')).toBe('catalog.field.owner');
        expect(fieldLabel('spec.unbekannt')).toBeNull();
        expect(changePath('component:default/opac')).toBe('/api/catalog/component/default/opac/changes');
    });
});
