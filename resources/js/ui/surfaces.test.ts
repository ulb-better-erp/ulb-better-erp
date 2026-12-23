import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

import { icons } from './Icon';
import { canvas, panel, primaryAction, sheet } from './surfaces';

/**
 * Surfaces and icons taken over from the owner's earlier design study (okf/design/tokens.md,
 * DS-SUR-01..03 and DS-ICO-01). Static, so the rules hold on pages no browser test visits.
 */
const ROOT = join(__dirname, '..');

function files(dir: string, ending: string): string[] {
    return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) return files(path, ending);
        return path.endsWith(ending) && !path.includes('.test.') ? [path] : [];
    });
}

const read = (path: string) => readFileSync(path, 'utf8');
const name = (path: string) => relative(ROOT, path);

describe('surfaces', () => {
    it('DS-SUR-01: every colour of a surface has its dark partner (DS-COL-03)', () => {
        for (const surface of [canvas, panel, sheet, primaryAction]) {
            const classes = surface.split(' ');
            const light = classes.filter((entry) => /^(bg|border)-[a-z]+(-\d+)?$/.test(entry) && entry !== 'border');
            expect(light.length, surface).toBeGreaterThan(0);
            for (const entry of light) {
                const property = entry.split('-')[0];
                expect(
                    classes.some((other) => other.startsWith(`dark:${property}-`)),
                    `${surface}: ${entry}`,
                ).toBe(true);
            }
        }
    });

    it('DS-SUR-01: canvas, panel and sheet are three different things', () => {
        expect(canvas).not.toBe(panel);
        for (const colour of canvas.split(' ')) expect(sheet.split(' ')).not.toContain(colour);
    });

    it('DS-SUR-01: body has the colours of the canvas', () => {
        const css = read(join(ROOT, '../css/app.css'));
        const body = /body\s*\{[^}]*@apply([^;]*);/.exec(css)?.[1] ?? '';
        for (const colour of canvas.split(' ')) expect(body.split(/\s+/)).toContain(colour);
    });

    it('DS-SUR-02: content sits on the sheet, on shell pages through <Page>, on the others directly', () => {
        expect(read(join(ROOT, 'shell/Page.tsx'))).toMatch(/className=\{sheet\}/);
        const bare = files(join(ROOT, 'pages'), '.tsx').filter(
            (path) => !/\.layout\s*=/.test(read(path)) && !/\$\{sheet\}|\{sheet\}/.test(read(path)),
        );
        expect(bare.map(name)).toEqual([]);
    });

    it('DS-SUR-03: only surfaces.ts and app.css colour a whole surface; pages do not repaint the canvas', () => {
        const repaint =
            /\b(?:min-h-screen|h-dvh|h-screen)\b[^'"`]*\bbg-|\bbg-[a-z]+-?\d*[^'"`]*\b(?:min-h-screen|h-dvh|h-screen)\b/;
        const hits = files(ROOT, '.tsx').filter((path) => repaint.test(read(path)));
        expect(hits.map(name)).toEqual([]);
    });
});

describe('type', () => {
    it('DS-TYP-03: body text is set in rem and its line is at least 24 px high', () => {
        const css = read(join(ROOT, '../css/app.css'));
        const body = /body\s*\{([^}]*)\}/.exec(css)?.[1] ?? '';
        const size = /font-size:\s*([\d.]+)rem;/.exec(body);
        const line = /line-height:\s*([\d.]+)rem;/.exec(body);
        expect(size, 'font-size in rem').not.toBeNull();
        expect(Number(size![1])).toBeGreaterThanOrEqual(0.875);
        expect(Number(line![1]) * 16).toBeGreaterThanOrEqual(24);
        expect(Number(line![1]) / Number(size![1])).toBeGreaterThanOrEqual(1.5);
    });
});

describe('actions', () => {
    it('DS-CMP-05: a filled action is the shared primary action; no page fills a control itself', () => {
        // A dark or accent background with light text on it is a filled control.
        const filled =
            /\bbg-(?:zinc|sky)-[6-9]00\b[^'"`]*\btext-white\b|\btext-white\b[^'"`]*\bbg-(?:zinc|sky)-[6-9]00\b/;
        const hits = files(ROOT, '.tsx').filter((path) => filled.test(read(path)));
        expect(hits.map(name)).toEqual([]);
        expect(primaryAction).toMatch(/\bbg-zinc-900\b.*\btext-white\b/);
    });

    it('DS-CMP-05: the primary action shows hover and disabled in both themes', () => {
        for (const state of ['hover:bg-', 'dark:hover:bg-', 'disabled:']) expect(primaryAction).toContain(state);
    });
});

describe('icons', () => {
    it('DS-ICO-01: only Icon.tsx draws an <svg>, hidden from assistive technology', () => {
        const drawing = files(ROOT, '.tsx').filter((path) => /<svg\b|<path\b|<use\b/.test(read(path)));
        // Besides icons only the chart of a dashboard tile (#414), which is content: named, with its data as a table.
        // and the canvas of the pipeline editor (#422): a named group whose nodes are buttons, mirrored by its list.
        expect(drawing.map(name)).toEqual(['bi/PipelineCanvas.tsx', 'ui/Chart.tsx', 'ui/Icon.tsx']);
        const pipelines = read(join(ROOT, 'bi/PipelineCanvas.tsx'));
        expect(pipelines).toMatch(/role="group"\s+aria-label=\{/);
        expect(pipelines).toMatch(/<foreignObject[^>]*>\s*<ActionButton/);
        expect(pipelines).not.toMatch(/aria-hidden|role="img"/);
        const chart = read(join(__dirname, 'Chart.tsx'));
        expect(chart).toMatch(/<svg\s+role="img"\s+aria-label=\{/);
        expect(chart).toMatch(/<DataTable answer=\{answer\} \/>/);
        const icon = read(join(__dirname, 'Icon.tsx'));
        expect(icon).toMatch(/<svg\s+aria-hidden="true"\s+focusable="false"/);
        expect(icon).toMatch(/stroke="currentColor"/);
    });

    it('DS-ICO-01: no character stands in for an icon', () => {
        // Arrows, geometric shapes, dingbats and emoji read aloud as their Unicode names.
        const glyph = /[←-⇿⌀-⏿■-➿\u{1f000}-\u{1faff}«»]/u;
        const hits = files(ROOT, '.tsx').filter((path) =>
            glyph.test(read(path).replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, '')),
        );
        expect(hits.map(name)).toEqual([]);
    });

    it('DS-ICO-01: every icon is one path of plain numbers', () => {
        for (const [key, path] of Object.entries(icons)) {
            expect(path, key).toMatch(/^[MmLlHhVvAaCcZz0-9 .,-]+$/);
        }
    });
});
