import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { anchorId, docsPath, holds, hrefOf, picturePath, shifted, textOf, type NavItem } from './docs';

const REF = 'component:default/opac';

describe('docs paths', () => {
    it('builds the page, picture and anchor addresses of an entity', () => {
        expect(docsPath(REF)).toBe('/catalog/component/default/opac/docs');
        expect(docsPath(REF, 'betrieb/suchindex.md', 'neu-aufbauen')).toBe(
            '/catalog/component/default/opac/docs?page=betrieb%2Fsuchindex.md#doc-neu-aufbauen',
        );
        expect(picturePath(REF, 'img/a b.png')).toBe(
            '/catalog/component/default/opac/docs-pictures?path=img%2Fa%20b.png',
        );
    });

    it('keeps pages in the app and sends the rest out', () => {
        expect(hrefOf(REF, { kind: 'page', path: 'index.md', anchor: null })).toEqual({
            href: '/catalog/component/default/opac/docs?page=index.md',
            inside: true,
        });
        expect(hrefOf(REF, { kind: 'anchor', id: 'start' })).toEqual({ href: '#doc-start', inside: false });
        expect(hrefOf(REF, { kind: 'web', url: 'https://example.org/' })).toEqual({
            href: 'https://example.org/',
            inside: false,
        });
    });
});

describe('docs anchors', () => {
    // Every element id the shell sets: a docs heading must never take one of them, or the skip link
    // and the chat panel would jump into the document.
    const shellIds = readdirSync(join(__dirname, '../shell'))
        .filter((file) => file.endsWith('.tsx'))
        .flatMap((file) => [...readFileSync(join(__dirname, '../shell', file), 'utf8').matchAll(/\bid="([^"]+)"/g)])
        .map((match) => match[1] ?? '');

    it('never gives a heading an id of the shell', () => {
        expect(shellIds).toContain('inhalt');
        for (const id of shellIds) expect(anchorId(id)).not.toBe(id);
        expect(shellIds.filter((id) => id.startsWith(anchorId('')))).toEqual([]);
    });
});

describe('docs nodes', () => {
    it('reads the text of a link, pictures by their alt text', () => {
        expect(
            textOf([
                'Siehe ',
                { tag: 'em', children: ['hier'] },
                { tag: 'img', image: 'a.png', alt: ' (Bild)', children: [] },
                { tag: 'img', image: 'b.png', children: [] },
            ]),
        ).toBe('Siehe hier (Bild)');
    });

    it('shifts headings one level down and leaves the rest', () => {
        expect(shifted('h1')).toBe('h2');
        expect(shifted('h5')).toBe('h6');
        expect(shifted('h6')).toBe('h6');
        expect(shifted('p')).toBe('p');
        expect(shifted('hr')).toBe('hr');
    });

    it('finds the page shown in the navigation', () => {
        const section: NavItem = {
            kind: 'section',
            title: 'Betrieb',
            items: [
                { kind: 'page', title: 'Suchindex', path: 'betrieb/suchindex.md' },
                { kind: 'link', title: 'Quellcode', url: 'https://example.org/' },
            ],
        };
        expect(holds(section, 'betrieb/suchindex.md')).toBe(true);
        expect(holds(section, 'index.md')).toBe(false);
        expect(holds({ kind: 'link', title: 'x', url: 'betrieb/suchindex.md' }, 'betrieb/suchindex.md')).toBe(false);
    });
});
