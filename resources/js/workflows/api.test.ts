import { describe, expect, it } from 'vitest';

import {
    categoryLabel,
    definitionText,
    documentPath,
    fromLabel,
    parseDefinition,
    rowsFor,
    rulesOf,
    starter,
    stateLabel,
    transitionPath,
    versionsPath,
    type Transition,
} from './api';

const transition: Transition = {
    key: 'freigeben',
    label: 'Freigeben',
    from: ['pruefung'],
    to: 'freigegeben',
    conditions: [
        { type: 'permission', key: 'workflows.manage' },
        { type: 'assignee' },
        { type: 'hook', key: 'approvals.approved' },
    ],
    validators: [{ type: 'comment' }],
    post_functions: [
        { type: 'assign_to_actor' },
        { type: 'unassign' },
        { type: 'set_resolution', value: 'Erledigt' },
        { type: 'clear_resolution' },
        { type: 'hook', key: 'tickets.close' },
        { type: 'feedback', message: 'Ihre Anfrage {{artifact}} ist {{state}}.' },
    ],
};

describe('workflow helpers', () => {
    it('gives the editor a row for every wrapped line', () => {
        expect(rowsFor('')).toBe(2);
        expect(rowsFor('ab\ncd', 36)).toBe(3);
        expect(rowsFor('x'.repeat(73), 36)).toBe(4);
    });

    it('builds the command paths', () => {
        expect(versionsPath(3)).toBe('/api/workflows/3/versions');
        expect(transitionPath('TK-7')).toBe('/api/workflow-documents/TK-7/transitions');
    });

    it('starts a new workflow with two states that reach each other', () => {
        const definition = starter();
        expect(definition.states.map((state) => state.key)).toEqual(['offen', 'erledigt']);
        expect(definition.transitions.map((t) => [t.from[0], t.to])).toEqual([
            ['offen', 'erledigt'],
            ['erledigt', 'offen'],
        ]);
    });

    it('round-trips the editor text and reports a parse error', () => {
        const parsed = parseDefinition(definitionText(starter()));
        expect(parsed).toEqual({ ok: true, value: starter() });
        const broken = parseDefinition('{ "states": ');
        expect(broken.ok).toBe(false);
    });

    it('describes every kind of rule in German', () => {
        expect(rulesOf(transition)).toEqual([
            'Recht „workflows.manage“ nötig',
            'Nur die zugewiesene Person',
            'Bedingung „approvals.approved“ muss erfüllt sein',
            'Kommentar nötig',
            'Weist der ausführenden Person zu',
            'Entfernt die Zuweisung',
            'Setzt die Lösung „Erledigt“',
            'Entfernt die Lösung',
            'Führt „tickets.close“ aus',
            'Rückmeldung an Anfragende: „Ihre Anfrage {{artifact}} ist {{state}}.“',
        ]);
    });

    it('names states, categories and the start of a transition', () => {
        const definition = starter();
        expect(stateLabel(definition, 'offen')).toBe('Offen');
        expect(stateLabel(definition, 'weg')).toBe('weg');
        expect(categoryLabel('in_progress')).toBe('In Arbeit');
        expect(categoryLabel('todo')).toBe('Zu erledigen');
        expect(fromLabel(definition, { ...transition, from: [] })).toBe('aus jedem Zustand');
        expect(fromLabel(definition, { ...transition, from: ['offen', 'erledigt'] })).toBe('Offen, Erledigt');
    });
});

describe('documentPath', () => {
    it('links the page of a document, escaped', () => {
        expect(documentPath('TK-7')).toBe('/workflows/documents/TK-7');
        expect(documentPath('a/b')).toBe('/workflows/documents/a%2Fb');
    });
});
