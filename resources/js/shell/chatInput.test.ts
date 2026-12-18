import { describe, expect, it } from 'vitest';

import {
    PREFILL_KEY,
    matching,
    mentionedIds,
    parsePeople,
    parseSlash,
    prefillOn,
    prefillText,
    replaceToken,
    storePrefill,
    tokenAt,
} from './chatInput';
import { memoryStore } from './storage';

describe('slash actions', () => {
    it('knows the space, thread and help actions', () => {
        expect(parseSlash('/raum')).toEqual({ kind: 'space' });
        expect(parseSlash(' /Space ')).toEqual({ kind: 'space' });
        expect(parseSlash('/thread')).toEqual({ kind: 'thread', artifact: null });
        expect(parseSlash('/thread wi-4')).toEqual({
            kind: 'thread',
            artifact: 'WI-4',
        });
        expect(parseSlash('/thread #TK-12')).toEqual({
            kind: 'thread',
            artifact: 'TK-12',
        });
        expect(parseSlash('/hilfe')).toEqual({ kind: 'help' });
        expect(parseSlash('/help')).toEqual({ kind: 'help' });
    });

    it('names anything else unknown and leaves plain text alone', () => {
        expect(parseSlash('/thread kein-id')).toEqual({
            kind: 'unknown',
            name: 'thread',
        });
        expect(parseSlash('/thread WI-4 WI-5')).toEqual({
            kind: 'unknown',
            name: 'thread',
        });
        expect(parseSlash('/raum jetzt')).toEqual({
            kind: 'unknown',
            name: 'raum',
        });
        expect(parseSlash('/löschen')).toEqual({
            kind: 'unknown',
            name: 'löschen',
        });
        expect(parseSlash('Hallo /raum')).toBeNull();
        expect(parseSlash('/raum\nzweite Zeile')).toBeNull();
    });
});

describe('tokens while typing', () => {
    it('finds a # or @ that starts a word and ends at the caret', () => {
        expect(tokenAt('siehe #WI', 9)).toEqual({
            trigger: '#',
            query: 'WI',
            start: 6,
        });
        expect(tokenAt('#', 1)).toEqual({ trigger: '#', query: '', start: 0 });
        expect(tokenAt('Hallo @Grace Ho', 15)).toEqual({
            trigger: '@',
            query: 'Grace Ho',
            start: 6,
        });
    });

    it('ignores # and @ inside words, after a line break or past a space for #', () => {
        expect(tokenAt('mail@example.org', 16)).toBeNull();
        expect(tokenAt('C#', 2)).toBeNull();
        expect(tokenAt('#WI fertig', 10)).toBeNull();
        expect(tokenAt('@Ada\nweiter', 11)).toBeNull();
        expect(tokenAt(`@${'x'.repeat(41)}`, 42)).toBeNull();
        expect(tokenAt('kein Token', 10)).toBeNull();
    });

    it('matches candidates by start or word start, at most eight', () => {
        expect(matching('ho', ['Grace Hopper', 'Holger', 'Ada'])).toEqual(['Grace Hopper', 'Holger']);
        expect(matching('', ['A', 'B'])).toEqual(['A', 'B']);
        expect(
            matching(
                'x',
                Array.from({ length: 10 }, (_, i) => `x${i}`),
            ),
        ).toHaveLength(8);
    });

    it('replaces the token and puts the caret after the inserted text', () => {
        const text = 'Hallo @Gra und mehr';
        const token = tokenAt(text, 10)!;
        expect(replaceToken(text, token, 10, '@Grace Hopper')).toEqual({
            text: 'Hallo @Grace Hopper und mehr',
            caret: 20,
        });
        const ref = tokenAt('siehe #tk', 9)!;
        expect(replaceToken('siehe #tk', ref, 9, 'TK-12')).toEqual({
            text: 'siehe TK-12 ',
            caret: 12,
        });
    });
});

describe('mentions', () => {
    const ada = { id: 1, name: 'Ada' };
    const grace = { id: 2, name: 'Grace Hopper' };

    it('sends only chosen persons still named in the text, once', () => {
        expect(mentionedIds('@Grace Hopper und @Ada', [grace, ada, grace])).toEqual([2, 1]);
        expect(mentionedIds('@Grace hat es gelöscht', [grace])).toEqual([]);
    });

    it('reads the persons of chat.members', () => {
        expect(parsePeople([{ id: 1, name: 'Ada' }, { id: 'x', name: 'B' }, { id: 3, name: '' }, null])).toEqual([ada]);
        expect(parsePeople({})).toEqual([]);
    });
});

// req: CHT-04.1
describe('prefill of the shown artifact', () => {
    it('is on unless switched off, and the choice is kept', () => {
        const store = memoryStore();
        expect(prefillOn(store)).toBe(true);
        storePrefill(store, false);
        expect(store.getItem(PREFILL_KEY)).toBe('off');
        expect(prefillOn(store)).toBe(false);
        storePrefill(store, true);
        expect(prefillOn(store)).toBe(true);
        expect(prefillOn(undefined)).toBe(true);
    });

    it('starts the input with the artifact ID', () => {
        expect(prefillText('TK-12', true)).toBe('TK-12 ');
        expect(prefillText('TK-12', false)).toBe('');
        expect(prefillText(null, true)).toBe('');
    });
});
