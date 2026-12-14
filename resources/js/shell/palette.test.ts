import { describe, expect, it } from 'vitest';

import type { ActionSpec } from '../ui/registry';
import { PER_GROUP, entriesOf, itemsOf, move, parse, rank, score, serverText, type PaletteEntry } from './palette';

const texts = { on: 'an', off: 'aus' };
const action = (spec: Partial<ActionSpec> & { id: string }): ActionSpec => ({
    label: spec.id,
    kind: 'button',
    disabledReason: null,
    ...spec,
});

describe('palette entries from the UI registry', () => {
    it('offers enabled, visible actions: links as pages once per target, the rest as commands', () => {
        const entries = entriesOf(
            [
                action({ id: 'shell.nav:assigned', label: 'Mir zugewiesen', kind: 'link', href: '/assigned' }),
                action({ id: 'shell.nav:assigned~2', label: 'Mir zugewiesen', kind: 'link', href: '/assigned' }),
                action({ id: 'shell.dark-mode', label: 'Dunkles Design', kind: 'switch', on: true }),
                action({ id: 'items.save', label: 'Speichern', disabledReason: 'Keine Änderung' }),
                action({ id: 'items.hidden', label: 'Versteckt' }),
                action({ id: 'shell.search-submit', label: 'Suchen', kind: 'submit' }),
                action({ id: 'shell.palette', label: 'Befehle' }),
                action({ id: 'palette.entry:x', label: 'Eintrag' }),
            ],
            (id) => id !== 'items.hidden',
            texts,
        );
        expect(entries).toEqual([
            {
                key: 'page:/assigned',
                group: 'pages',
                label: 'Mir zugewiesen',
                detail: null,
                target: { visit: '/assigned' },
            },
            {
                key: 'command:shell.dark-mode',
                group: 'commands',
                label: 'Dunkles Design',
                detail: 'an',
                target: { press: 'shell.dark-mode' },
            },
        ]);
    });

    it('puts the shell navigation first, also when its links are not mounted (phone menu closed)', () => {
        const entries = entriesOf(
            [action({ id: 'page.link', label: 'Start hier', kind: 'link', href: '/' })],
            () => true,
            texts,
            [
                { label: 'Start', href: '/' },
                { label: 'Raum A', href: '/spaces/1' },
            ],
        );
        expect(entries.map((entry) => `${entry.label} ${entry.key}`)).toEqual([
            'Start page:/',
            'Raum A page:/spaces/1',
        ]);
    });

    it('turns the server groups into items with their heading', () => {
        expect(itemsOf([{ group: 'Anfragen', hits: [{ title: 'Drucker', href: '/tickets/3' }] }])).toEqual([
            {
                key: 'item:/tickets/3',
                group: 'items',
                label: 'Drucker',
                detail: 'Anfragen',
                target: { visit: '/tickets/3' },
            },
        ]);
    });
});

describe('palette matching', () => {
    it('matches characters in order, ignoring case and accents', () => {
        expect(score('mzg', 'Mir zugewiesen')).not.toBeNull();
        expect(score('ANDER', 'Änderungen')).not.toBeNull();
        expect(score('zm', 'Mir zugewiesen')).toBeNull();
        expect(score('', 'x')).toBe(0);
    });

    it('ranks word starts and runs above scattered matches', () => {
        expect(score('kat', 'Software-Katalog')!).toBeGreaterThan(score('kat', 'Kreditkarte')!);
        expect(score('st', 'Start')!).toBeGreaterThan(score('st', 'Anfragen bearbeiten mit Sorgfalt')!);
    });

    it('groups commands before pages before items, best first, capped per group', () => {
        const entry = (key: string, group: PaletteEntry['group'], label: string): PaletteEntry => ({
            key,
            group,
            label,
            detail: null,
            target: { visit: `/${key}` },
        });
        const entries = [
            entry('i', 'items', 'Start der Migration'),
            entry('p', 'pages', 'Start'),
            entry('c2', 'commands', 'Status setzen'),
            entry('c1', 'commands', 'Start'),
            entry('x', 'pages', 'Wiki'),
        ];
        expect(rank(entries, 'sta').map((found) => found.key)).toEqual(['c1', 'c2', 'p', 'i']);
        expect(rank(entries, '> sta').map((found) => found.key)).toEqual(['c1', 'c2']);
        const many = Array.from({ length: 20 }, (_, n) => entry(`c${n}`, 'commands', `Befehl ${n}`));
        expect(rank(many, 'bef')).toHaveLength(PER_GROUP);
    });

    it('keeps every item the server found, even when its label does not match (found by name)', () => {
        const item: PaletteEntry = {
            key: '/catalog/component/default/opac',
            group: 'items',
            label: 'Online-Katalog',
            detail: null,
            target: { visit: '/c' },
        };
        expect(rank([item], 'opac')).toEqual([item]);
        expect(rank([item], '> opac')).toEqual([]);
    });

    it('keeps the server order of items', () => {
        const item = (key: string, label: string): PaletteEntry => ({
            key,
            group: 'items',
            label,
            detail: null,
            target: { visit: key },
        });
        expect(rank([item('/a', 'Zettel Katalog'), item('/b', 'Katalog')], 'kat').map((found) => found.key)).toEqual([
            '/a',
            '/b',
        ]);
    });

    it('reads the command prefix and asks the server only when it can find something', () => {
        expect(parse('  > dunkel ')).toEqual({ text: 'dunkel', commandsOnly: true });
        expect(parse('wiki ')).toEqual({ text: 'wiki', commandsOnly: false });
        expect(serverText('w')).toBeNull();
        expect(serverText('>wiki')).toBeNull();
        expect(serverText(' wiki ')).toBe('wiki');
    });

    it('moves the active entry with wrap-around', () => {
        expect(move(0, 3, 'ArrowDown')).toBe(1);
        expect(move(2, 3, 'ArrowDown')).toBe(0);
        expect(move(0, 3, 'ArrowUp')).toBe(2);
        expect(move(-1, 3, 'ArrowUp')).toBe(2);
        expect(move(0, 0, 'ArrowDown')).toBe(-1);
    });
});
