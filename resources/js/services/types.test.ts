import { describe, expect, it } from 'vitest';

import {
    board,
    entriesOf,
    figure,
    formValue,
    healthPath,
    isList,
    rowsFor,
    sections,
    shown,
    stepPath,
    targetText,
    valuesOf,
    type DataSetField,
    type Indicator,
    type Summary,
} from './types';

const text: DataSetField = {
    element: '1.3',
    section: 'Beschreibung',
    key: 'name',
    label: 'Bezeichnung',
    type: 'text',
    help: 'h',
};
const open: DataSetField = {
    element: '1.8',
    section: 'Einordnung',
    key: 'keywords',
    label: 'Schlagwörter',
    type: 'open_list',
    help: 'h',
};
const groups: DataSetField = {
    element: '3.1',
    section: 'Akteure',
    key: 'targetGroups',
    label: 'Zielgruppen',
    type: 'closed_list',
    help: 'h',
    options: ['Gäste', 'Lehrende'],
    multiple: true,
};
const single: DataSetField = { ...groups, key: 'visibilityLevel', multiple: false, section: 'Beschreibung' };
const auto: DataSetField = {
    element: '1.1',
    section: 'Beschreibung',
    key: 'id',
    label: 'Service-ID',
    type: 'auto',
    help: 'h',
};

describe('service form', () => {
    it('knows which fields are lists', () => {
        expect([text, open, groups, single, auto].map(isList)).toEqual([false, true, true, false, false]);
    });

    it('reads stored values into the form', () => {
        expect(formValue(text, 'Fernleihe')).toBe('Fernleihe');
        expect(formValue(text, null)).toBe('');
        expect(formValue(open, ['a', 3, 'b'])).toEqual(['a', 'b']);
        expect(formValue(open, 'a')).toEqual([]);
    });

    it('gives a text field rows enough for its content', () => {
        expect(rowsFor('', 1)).toBe(1);
        expect(rowsFor('', 4)).toBe(4);
        expect(rowsFor('x'.repeat(41), 1)).toBe(4);
        expect(rowsFor('a\nb', 1)).toBe(3);
        expect(rowsFor('x'.repeat(5000), 1)).toBe(30);
    });

    it('splits an open list typed as text', () => {
        expect(entriesOf(' a, b\nc ,, ')).toEqual(['a', 'b', 'c']);
    });

    // req: SVC-02.4
    it('sends every fillable field and clears empty ones', () => {
        const values = valuesOf([auto, text, open, groups], { name: ' ', keywords: ['x'], targetGroups: [] });
        expect(values).toEqual({ name: null, keywords: ['x'], targetGroups: null });
        expect(valuesOf([open], { keywords: ' a, b ,' })).toEqual({ keywords: ['a', 'b'] });
    });

    it('shows values and groups fields by section', () => {
        expect(shown(['a', 'b'])).toBe('a, b');
        expect(shown([])).toBeNull();
        expect(shown(' ')).toBeNull();
        expect(shown(3)).toBeNull();
        expect(
            sections([auto, text, single, open, groups]).map((group) => [group.section, group.fields.length]),
        ).toEqual([
            ['Beschreibung', 3],
            ['Einordnung', 1],
            ['Akteure', 1],
        ]);
    });
});

function summary(id: number, phase: Summary['phase'], step: Summary['step']): Summary {
    return {
        id,
        service_id: `SV-${id}`,
        name: `S${id}`,
        short_description: '',
        phase,
        phase_label: phase,
        step,
        step_label: step,
        status: '',
        visibility: 'privat',
        owner_unit_id: 1,
        owner_unit: 'Team',
    };
}

// req: SVC-03.1
describe('board', () => {
    it('shows every phase in order with both sub-columns and the decision point ahead', () => {
        const columns = board([
            summary(1, 'design', 'ready'),
            summary(2, 'design', 'working'),
            summary(3, 'operate', 'working'),
        ]);
        expect(columns.map((column) => [column.phase, column.point])).toEqual([
            ['idea', 1],
            ['concretise', 2],
            ['design', 3],
            ['implement', 4],
            ['operate', null],
        ]);
        expect(columns[2]?.ready.map((service) => service.id)).toEqual([1]);
        expect(columns[2]?.working.map((service) => service.id)).toEqual([2]);
        expect(columns[4]?.working.map((service) => service.id)).toEqual([3]);
        expect(columns[0]?.working).toEqual([]);
    });

    it('addresses the step commands of a service', () => {
        expect(stepPath(7, 'ready')).toBe('/api/services/7/ready');
        expect(stepPath(7, 'rework')).toBe('/api/services/7/rework');
    });
});

// req: SVC-11.4
describe('health metrics', () => {
    const availability: Indicator = {
        key: 'availability',
        label: 'Verfügbarkeit',
        value: 99.7,
        unit: '%',
        target: 99.5,
        direction: 'higher',
        rating: 'on_target',
        rating_label: 'im Ziel',
    };

    it('writes numbers the German way with their unit', () => {
        expect(figure(99.7, '%')).toBe('99,7 %');
        expect(figure(1840, '')).toBe('1.840');
        expect(figure(2.345, 'Tage')).toBe('2,35 Tage');
    });

    it('names the good side of the target in words', () => {
        expect(targetText(availability)).toBe('mindestens 99,5 %');
        expect(targetText({ ...availability, direction: 'lower', target: 2, unit: '' })).toBe('höchstens 2');
        expect(targetText({ ...availability, target: null })).toBeNull();
        expect(healthPath(7)).toBe('/api/services/7/health');
    });
});
