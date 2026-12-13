import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

import { checkId, uiKey } from './registry';

// A UI ID built from a template literal is only checked when the component renders: `checkId` throws
// and the whole page goes blank. Found in #31: `chat.suggest:${thread}:${key}` had a second colon and
// broke the chat column as soon as a suggestion appeared. This test builds every template ID with a
// sample value in each slot (an artifact ID, as most keys are), so a broken shape fails before render.

const JS = join(__dirname, '..');

function sources(dir: string): string[] {
    return readdirSync(dir).flatMap((name) => {
        const path = join(dir, name);
        if (statSync(path).isDirectory()) return sources(path);
        return name.endsWith('.tsx') ? [path] : [];
    });
}

/** Every `uiId={`...`}` template of the source, and every `uiIdOf={(x) => `...`}` (a list that names its
 * rows, issue 36), with each `${...}` slot filled by `WI-4`. */
const TEMPLATE = /uiId(?:Of)?=\{(?:\([^)]*\)\s*=>\s*)?`([^`]*)`\}/g;

function templateIds(source: string): string[] {
    return [...source.matchAll(TEMPLATE)].map((match) => match[1].replace(/\$\{[^}]*\}/g, 'WI-4'));
}

describe('UI IDs built from templates', () => {
    it('fills the slots of a template', () => {
        expect(templateIds('<A uiId={`chat.view:${thread}`} /> <B uiId="x.y" />')).toEqual(['chat.view:WI-4']);
        expect(templateIds('<L uiIdOf={(file) => `wiki.file:${file.id}`} />')).toEqual(['wiki.file:WI-4']);
    });

    it('keep the naming rule of the UI bridge for any value in their slots', () => {
        const broken = sources(JS).flatMap((path) =>
            templateIds(readFileSync(path, 'utf8')).flatMap((id) => {
                try {
                    checkId(id);
                    return [];
                } catch {
                    return [`${relative(JS, path)}: ${id}`];
                }
            }),
        );
        expect(broken).toEqual([]);
    });
});

// Found in #336: a catalog reference (`component:default/opac`) or a URL in a key slot holds `:` and `/`,
// which the `WI-4` sample above never shows. A slot fed by a text-like field must pass through `uiKey`.
const TEXT_FIELD = /\.(ref|target|url|href|path|name|title|label|text|value)$/;

/** The `${...}` slots of every `uiId` template of the source that read a text-like field unwrapped. */
function unwrappedTextSlots(source: string): string[] {
    return [...source.matchAll(TEMPLATE)].flatMap((match) =>
        [...match[1].matchAll(/\$\{([^}]*)\}/g)]
            .map((slot) => slot[1].trim())
            .filter((slot) => TEXT_FIELD.test(slot) && !slot.startsWith('uiKey(')),
    );
}

describe('UI ID keys from data', () => {
    it('turns any text into a valid key, never two texts into one', () => {
        const samples = [
            '',
            'opac',
            'component:default/opac',
            'a:b',
            'a/b',
            'a_3a_b',
            'a b',
            'ä€😀',
            'https://x.y/?a=1#b',
            '_',
        ];
        for (const sample of samples) expect(() => checkId(`area.name:${uiKey(sample)}`)).not.toThrow();
        expect(new Set(samples.map(uiKey)).size).toBe(samples.length);
        expect(uiKey('TK-3.1')).toBe('TK-3.1');
    });

    it('finds text-like slots outside uiKey', () => {
        expect(
            unwrappedTextSlots('<A uiId={`x.open:${entity.ref}`} /> <B uiId={`x.y:${uiKey(view.target)}`} />'),
        ).toEqual(['entity.ref']);
        expect(unwrappedTextSlots('<A uiId={`x.open:${file.id}`} />')).toEqual([]);
    });

    it('wraps every text-like slot of every page in uiKey', () => {
        const unwrapped = sources(JS).flatMap((path) =>
            unwrappedTextSlots(readFileSync(path, 'utf8')).map((slot) => `${relative(JS, path)}: ${slot}`),
        );
        expect(unwrapped).toEqual([]);
    });
});
