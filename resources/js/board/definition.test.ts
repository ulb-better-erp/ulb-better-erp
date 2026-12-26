import { describe, expect, it } from 'vitest';

import { type Definition, definitionOf, definitionPath, formOf, toggled } from './definition';

const values = [
    { key: 'opened', label: 'Offen' },
    { key: 'closed', label: 'Erledigt' },
    { key: null, label: 'Ohne Wert' },
];

describe('the board definition form (#219)', () => {
    it('reads a stored definition and writes it back unchanged', () => {
        const stored: Definition = {
            axis: { fields: ['work_items.state'], mode: 'manual', subset: [['closed'], [null]] },
            filter: [{ field: 'work_items.blocked', values: ['free'] }],
        };
        const form = formOf(stored);
        expect(form).toEqual({
            fields: ['work_items.state'],
            mode: 'manual',
            subset: ['closed', null],
            filterField: 'work_items.blocked',
            filterValues: ['free'],
        });
        expect(definitionOf(form, stored)).toEqual(stored);
    });

    it('turns no field into columns set up by hand and keeps what the form does not show', () => {
        const stored: Definition = {
            axis: { fields: ['a', 'b'], mode: 'manual', subset: [['1', '2']] },
            filter: [
                { field: 'a', values: ['1'] },
                { field: 'b', values: [null] },
            ],
        };
        const form = formOf(stored);
        expect(definitionOf(form, stored)).toEqual(stored);
        expect(definitionOf({ ...form, fields: [] }, stored).axis).toBeNull();
        expect(definitionOf({ ...form, filterField: '' }, stored).filter).toEqual([{ field: 'b', values: [null] }]);
        expect(definitionOf({ ...form, mode: 'all' }, stored).axis).toEqual({
            fields: ['a', 'b'],
            mode: 'all',
            subset: [],
        });
        expect(definitionOf({ ...form, fields: ['a', 'c'] }, stored).axis?.subset).toEqual([]);
    });

    it('keeps a chosen subset in the order of the values', () => {
        expect(toggled(['closed'], 'opened', values)).toEqual(['opened', 'closed']);
        expect(toggled(['opened', null], 'opened', values)).toEqual([null]);
        expect(definitionPath(4)).toBe('/api/board/spaces/4/definition');
    });
});
