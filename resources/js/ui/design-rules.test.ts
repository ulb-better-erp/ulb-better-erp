import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

import { de } from '../i18n/de';
import { DARK_INK_FROM, LIGHT_BORDER_UP_TO, LIGHT_UP_TO, colourRoles, fixedColours } from './tokens';

/**
 * Static design rules of the web client (okf/design/). Each `it` names the rule ID it enforces.
 * The rules read the source, so they hold on pages no browser test visits.
 */
const ROOT = join(__dirname, '..');

function tsxFiles(dir: string): string[] {
    return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) return tsxFiles(path);
        return path.endsWith('.tsx') && !path.endsWith('.test.tsx') ? [path] : [];
    });
}

/** Source without comments, so an example in a comment does not count. */
function code(source: string): string {
    return source
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
        .replace(/\{\/\*[\s\S]*?\*\/\}/g, '');
}

/** Every string literal ('…', "…", `…` with its `${}` parts cut out), with its line. */
function literals(source: string): { line: number; text: string }[] {
    const found: { line: number; text: string }[] = [];
    const pattern = /'([^'\n]*)'|"([^"\n]*)"|`([^`]*)`/g;
    for (const match of source.matchAll(pattern)) {
        const text = (match[1] ?? match[2] ?? match[3] ?? '').replace(/\$\{[^}]*\}/g, ' ');
        found.push({ line: source.slice(0, match.index).split('\n').length, text });
    }
    return found;
}

const COLOUR =
    /^((?:[a-z0-9-]+:)*)(bg|text|border(?:-[trblxy])?|ring|outline|fill|stroke|decoration|divide(?:-[xy])?|from|via|to|accent|caret|shadow)-([a-z]+)(?:-(\d{2,3}))?(?:\/\d+)?$/;
const ARBITRARY_COLOUR =
    /(?:^|\s|:)(?:bg|text|border(?:-[trblxy])?|ring|outline|fill|stroke|decoration|divide|from|via|to|accent|caret|shadow)-\[/;
const NOT_A_COLOUR = new Set([
    // Sizes, alignment and styles that share a prefix with colour utilities.
    'xs',
    'sm',
    'base',
    'lg',
    'xl',
    'left',
    'center',
    'right',
    'justify',
    'start',
    'end',
    'none',
    'solid',
    'dashed',
    'dotted',
    'double',
    'clip',
    'wrap',
    'nowrap',
    'balance',
    'pretty',
    'ellipsis',
    'inner',
    'fixed',
    'local',
    'scroll',
    'auto',
    'cover',
    'contain',
    'top',
    'bottom',
    'repeat',
    'origin',
]);

interface Hit {
    line: number;
    rule: string;
    what: string;
}

/** DS-COL-01..03: arbitrary colours, families outside the roles, light colours without a dark one. */
export function colourHits(source: string): Hit[] {
    const families = new Set<string>(Object.values(colourRoles));
    const fixed = new Set<string>(fixedColours);
    return literals(code(source)).flatMap(({ line, text }) => {
        const hits: Hit[] = [];
        if (ARBITRARY_COLOUR.test(text)) hits.push({ line, rule: 'DS-COL-01', what: 'arbitrary colour value' });
        const tokens = text.split(/\s+/).filter(Boolean);
        const parsed = tokens.flatMap((token) => {
            const m = COLOUR.exec(token);
            if (!m || NOT_A_COLOUR.has(m[3]!) || /^\d/.test(m[3]!)) return [];
            const [, prefix = '', property = '', family = '', shade] = m;
            if (shade === undefined && !fixed.has(family)) return [];
            return [{ token, prefix, property: property.replace(/-.*$/, ''), family, shade: Number(shade ?? -1) }];
        });
        for (const colour of parsed) {
            if (!fixed.has(colour.family) && !families.has(colour.family)) {
                hits.push({ line, rule: 'DS-COL-02', what: `${colour.token}: family outside the colour roles` });
            }
            if (colour.prefix.includes('dark:')) continue;
            const light =
                (colour.property === 'bg' &&
                    (colour.family === 'white' || (colour.shade >= 0 && colour.shade <= LIGHT_UP_TO))) ||
                (colour.property === 'border' && colour.shade >= 0 && colour.shade <= LIGHT_BORDER_UP_TO) ||
                (colour.property === 'text' && (colour.family === 'black' || colour.shade >= DARK_INK_FROM));
            const paired = parsed.some(
                (other) => other.prefix === `dark:${colour.prefix}` && other.property === colour.property,
            );
            if (light && !paired) {
                hits.push({
                    line,
                    rule: 'DS-COL-03',
                    what: `${colour.token} has no dark: counterpart in the same class list`,
                });
            }
        }
        return hits;
    });
}

/** DS-TXT-01: visible text and accessible names come from t(), never from a literal in JSX. */
export function literalTextHits(source: string): Hit[] {
    const lines = code(source).split('\n');
    const letters = /[A-Za-zÄÖÜäöüß]{2,}/;
    return lines.flatMap((text, index) => {
        const hits: Hit[] = [];
        for (const match of text.matchAll(/(?<!=)>([^<>{}=():;]+)</g)) {
            if (letters.test(match[1]!))
                hits.push({ line: index + 1, rule: 'DS-TXT-01', what: `literal text "${match[1]!.trim()}"` });
        }
        const attribute = /\b(title|aria-label|placeholder|alt|label)="([^"]*)"/.exec(text);
        if (attribute && letters.test(attribute[2]!)) {
            hits.push({ line: index + 1, rule: 'DS-TXT-01', what: `literal ${attribute[1]}` });
        }
        // Text on a line of its own between tags.
        const previous =
            lines
                .slice(0, index)
                .reverse()
                .find((line) => line.trim() !== '') ?? '';
        if (/^\s*[A-Za-zÄÖÜäöüß][A-Za-zÄÖÜäöüß0-9 ,.!?–-]*$/.test(text) && /[^=]>\s*$/.test(previous)) {
            hits.push({ line: index + 1, rule: 'DS-TXT-01', what: `literal text "${text.trim()}"` });
        }
        return hits;
    });
}

/** DS-LAY-02: a page in the shell uses <Page> (title + one h1); a page without it sets both itself. */
export function pageHits(source: string): Hit[] {
    const text = code(source);
    const inShell = /\.layout\s*=\s*\([^)]*\)\s*=>\s*<Shell>/.test(text);
    if (inShell)
        return /<Page\b/.test(text) ? [] : [{ line: 1, rule: 'DS-LAY-02', what: 'shell page without <Page title>' }];
    const hits: Hit[] = [];
    if (!/<Head\s+title=/.test(text)) hits.push({ line: 1, rule: 'DS-LAY-02', what: 'page without <Head title>' });
    if (!/<h1\b/.test(text)) hits.push({ line: 1, rule: 'DS-LAY-02', what: 'page without <h1>' });
    return hits;
}

/** DS-CMP-04: a dialog is a native <dialog> with a name; no ARIA-only dialog. */
export function dialogHits(source: string): Hit[] {
    const lines = code(source).split('\n');
    return lines.flatMap((text, index) => {
        if (/role=["'](dialog|alertdialog)["']/.test(text)) {
            return [{ line: index + 1, rule: 'DS-CMP-04', what: 'ARIA dialog role; use <dialog>' }];
        }
        if (/<dialog\b/.test(text)) {
            const tag = lines.slice(index, index + 8).join(' ');
            const head = /^[\s\S]*?[^=]>/.exec(tag)?.[0] ?? tag;
            if (!/aria-labelledby=|aria-label=/.test(head)) {
                return [{ line: index + 1, rule: 'DS-CMP-04', what: '<dialog> without a name' }];
            }
        }
        return [];
    });
}

function leaves(node: object): string[] {
    return Object.values(node).flatMap((value) => (typeof value === 'string' ? [value] : leaves(value as object)));
}

/** DS-TXT-03 and DS-TXT-04: the formal address and German typography in the text table. */
export function textTableHits(texts: string[]): string[] {
    return texts.flatMap((text) => {
        const hits: string[] = [];
        if (/\b(du|dich|dir|dein\w*|euch|euer\w*)\b/i.test(text)) hits.push(`DS-TXT-03 informal address: ${text}`);
        if (text.includes('...')) hits.push(`DS-TXT-04 three dots instead of …: ${text}`);
        if (/"/.test(text)) hits.push(`DS-TXT-04 straight quotes instead of „…“: ${text}`);
        return hits;
    });
}

const DESIGN = join(ROOT, '../../okf/design/components.md');
/** One page per component, so a new component never edits the shared list in components.md. */
const DESIGN_PAGES = join(ROOT, '../../okf/design/components');

/** The text DS-DOC-01 searches: components.md and every page under okf/design/components/. */
export function designText(main: string, pages: string[]): string {
    return [main, ...pages].join('\n');
}

/** DS-DOC-01: every component file and every exported control is described in okf/design/components.md or a page under okf/design/components/. */
export function undocumented(doc: string, componentFiles: string[], controls: string): string[] {
    const names = [
        ...componentFiles.map((path) =>
            path
                .split('/')
                .pop()!
                .replace(/\.tsx$/, ''),
        ),
        ...[...controls.matchAll(/^export function (\w+)/gm)].map((match) => match[1]!),
    ];
    return [...new Set(names)].filter((name) => !doc.includes(`\`${name}\``));
}

/** DS-FRM-02: a `role="alert"` message comes only from `FieldError` in resources/js/ui/controls.tsx. */
export function alertHits(source: string, path: string): Hit[] {
    if (path.endsWith('/ui/controls.tsx')) return [];
    return [...code(source).matchAll(/role=["'{]+alert/g)].map((match) => ({
        line: code(source).slice(0, match.index).split('\n').length,
        rule: 'DS-FRM-02',
        what: 'role="alert" outside FieldError and Alert; use FieldError for a field (so the field can name it), Alert for the page',
    }));
}

/**
 * DS-LAY-05: a page without the shell layout renders `LegalLinks` (statement on accessibility, privacy notice,
 * imprint; #240, #271), its own pages included.
 */
export function accessibilityLinkHits(source: string): Hit[] {
    if (/\.layout\s*=\s*\([^)]*\)\s*=>\s*<Shell>/.test(source) || source.includes('<LegalLinks')) return [];
    return [{ line: 1, rule: 'DS-LAY-05', what: 'page has neither the shell nor LegalLinks' }];
}

/**
 * DS-A11Y-02: no segmented date or time field. Chromium gives `date`, `time`, `datetime-local`, `month` and
 * `week` one Tab stop per segment on a phone, so the keyboard walk reaches the field several times and runs
 * out before the controls after it (found on the ticket page, #50). Use a text field with a stated format.
 */
export function segmentedFieldHits(source: string): Hit[] {
    return code(source)
        .split('\n')
        .flatMap((text, index) =>
            /\btype=\{?["'`](date|time|datetime-local|month|week)["'`]\}?/.test(text)
                ? [{ line: index + 1, rule: 'DS-A11Y-02', what: 'segmented date or time field; use a text field' }]
                : [],
        );
}

/**
 * DS-FRM-05: a field is never emptied with `setText('')`. After a send that would also wipe what the user
 * typed while the request ran (#332: the note field, required, was emptied and blocked its own save). Use
 * `setText(clearSent(sent))` from ui/fields.ts, which empties only a field that still holds the sent text.
 */
export function emptiedFieldHits(source: string): Hit[] {
    return code(source)
        .split('\n')
        .flatMap((text, index) =>
            /\bset[A-Z]\w*\(\s*(''|""|``)\s*\)/.test(text)
                ? [{ line: index + 1, rule: 'DS-FRM-05', what: "field emptied with set…(''); use clearSent(sent)" }]
                : [],
        );
}

const SCROLLS = /(?:^|[\s'"`:])overflow(?:-[xy])?-(?:auto|scroll)(?=[\s'"`]|$)/;
const OPENING_TAG = /<([A-Za-z][\w.]*)((?:[^<>{}]|\{(?:[^{}]|\{[^{}]*\})*\})*)>/g;

/**
 * DS-A11Y-01 (axe `scrollable-region-focusable`, WCAG 2.1.1): an element that scrolls its content
 * (`overflow-auto`, `overflow-x-auto`, `overflow-y-scroll`, …) is focusable with `tabIndex={0}` (or a
 * `tabIndex` that is 0 whenever it scrolls), so
 * the keyboard can scroll it. axe reports it only when the content really overflows and holds nothing
 * focusable, which depends on the data and the screen width; this rule holds on every page.
 */
export function scrollRegionHits(source: string): Hit[] {
    // Comments blanked but their line breaks kept, so the lines stay those of the file.
    const text = source.replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, (comment) => comment.replace(/[^\n]/g, ' '));
    return [...text.matchAll(OPENING_TAG)]
        .filter((match) => SCROLLS.test(match[2]!) && !/\btabIndex=\{(?!-1\})/.test(match[2]!))
        .map((match) => ({
            line: text.slice(0, match.index).split('\n').length,
            rule: 'DS-A11Y-01',
            what: `<${match[1]}> scrolls but is not focusable; add tabIndex={0} (axe scrollable-region-focusable)`,
        }));
}

function report(check: (source: string) => Hit[], files: string[]): string[] {
    return files.flatMap((path) =>
        check(readFileSync(path, 'utf8')).map(
            (hit) => `resources/js/${relative(ROOT, path)}:${hit.line}: ${hit.rule} ${hit.what} (okf/design/)`,
        ),
    );
}

describe('design rules: the checks themselves', () => {
    it('DS-COL-01 finds arbitrary colour values', () => {
        expect(colourHits("'bg-[#1b1b18] px-2'").map((hit) => hit.rule)).toContain('DS-COL-01');
        expect(colourHits("'border-[#1b1b18]/20'").map((hit) => hit.rule)).toContain('DS-COL-01');
        expect(colourHits("'w-[3rem] grid-cols-[16rem_1fr]'")).toEqual([]);
    });

    it('DS-COL-02 allows only the colour roles', () => {
        expect(colourHits("'bg-emerald-600 dark:bg-emerald-600'").map((hit) => hit.rule)).toEqual([
            'DS-COL-02',
            'DS-COL-02',
        ]);
        expect(colourHits("'bg-sky-700 text-white text-sm text-center border-r'")).toEqual([]);
    });

    it('DS-COL-03 wants a dark counterpart for light surfaces, light borders and dark ink', () => {
        expect(colourHits("'bg-white'").map((hit) => hit.rule)).toEqual(['DS-COL-03']);
        expect(colourHits("'hover:bg-zinc-100 dark:bg-zinc-800'").map((hit) => hit.rule)).toEqual(['DS-COL-03']);
        expect(colourHits("'hover:bg-zinc-100 dark:hover:bg-zinc-800'")).toEqual([]);
        expect(colourHits("'text-red-700 dark:text-red-300 border-zinc-300 dark:border-zinc-600'")).toEqual([]);
        expect(colourHits("'bg-red-800 text-white'")).toEqual([]);
        expect(colourHits("`rounded ${open ? 'bg-zinc-200 dark:bg-zinc-800' : ''}`")).toEqual([]);
    });

    it('DS-TXT-01 finds literal text and literal accessible names', () => {
        expect(literalTextHits('<p>Hallo Welt</p>').map((hit) => hit.rule)).toEqual(['DS-TXT-01']);
        expect(literalTextHits('<img alt="Logo" />').map((hit) => hit.rule)).toEqual(['DS-TXT-01']);
        expect(literalTextHits('<p>\n    Hallo Welt\n</p>').map((hit) => hit.rule)).toEqual(['DS-TXT-01']);
        expect(literalTextHits("<p>{t('home.welcome')}</p>")).toEqual([]);
        expect(literalTextHits('<span>{a} · </span>')).toEqual([]);
        expect(literalTextHits('const x = useState<Theme>(() => a);')).toEqual([]);
        // An arrow's return type is code, not text between tags.
        expect(literalTextHits('run: () => Promise<unknown>,')).toEqual([]);
        expect(literalTextHits('<p aria-labelledby="raeume">')).toEqual([]);
    });

    it('DS-LAY-02 wants a title and one h1 per page', () => {
        expect(pageHits('X.layout = (page: ReactNode) => <Shell>{page}</Shell>; <Page title={a}>')).toEqual([]);
        expect(pageHits('X.layout = (page: ReactNode) => <Shell>{page}</Shell>;')).toHaveLength(1);
        expect(pageHits('<Head title={a} /><h1>{a}</h1>')).toEqual([]);
        expect(pageHits('<main />')).toHaveLength(2);
    });
});

describe('design rules: more checks', () => {
    it('DS-CMP-04 wants a named native dialog', () => {
        expect(dialogHits('<div role="dialog">').map((hit) => hit.rule)).toEqual(['DS-CMP-04']);
        expect(dialogHits('<dialog\n    ref={d}\n    className="m-auto"\n>')).toHaveLength(1);
        expect(dialogHits('<dialog\n    ref={d}\n    aria-labelledby="x"\n>')).toEqual([]);
        expect(dialogHits('<dialog\n    onClose={() => x()}\n    aria-labelledby="x"\n>')).toEqual([]);
    });

    it('DS-FRM-05 finds fields emptied without clearSent', () => {
        expect(emptiedFieldHits("setText('');").map((hit) => hit.rule)).toEqual(['DS-FRM-05']);
        expect(emptiedFieldHits('setBody( "" )')).toHaveLength(1);
        expect(emptiedFieldHits('setText(clearSent(sent));')).toEqual([]);
        expect(emptiedFieldHits("setError(null); reset('');")).toEqual([]);
        expect(emptiedFieldHits("// setText('') in a comment")).toEqual([]);
    });

    it('DS-A11Y-01 finds a scrolling element the keyboard cannot reach', () => {
        expect(scrollRegionHits('<div className="overflow-x-auto">').map((hit) => hit.rule)).toEqual(['DS-A11Y-01']);
        expect(scrollRegionHits('<main\n  className={`min-h-0 overflow-y-auto ${sheet}`}\n>')).toHaveLength(1);
        expect(scrollRegionHits("<div className={'overflow-auto'} tabIndex={-1}>")).toHaveLength(1);
        expect(scrollRegionHits('<div className="pb-2 overflow-scroll">')).toHaveLength(1);
        expect(scrollRegionHits('<div className="overflow-x-auto" tabIndex={0}>')).toEqual([]);
        expect(
            scrollRegionHits(
                "<div className={a ? 'overflow-hidden' : 'overflow-y-auto'} tabIndex={a ? undefined : 0}>",
            ),
        ).toEqual([]);
        expect(scrollRegionHits('<main className={`overflow-y-auto ${sheet}`} tabIndex={0}>')).toEqual([]);
        expect(scrollRegionHits('<div className="overflow-hidden overflow-x-clip">')).toEqual([]);
        expect(scrollRegionHits('{/* <div className="overflow-auto"> */}')).toEqual([]);
        expect(scrollRegionHits('// a note\n<div\n  className="overflow-auto">')[0]?.line).toBe(2);
    });

    it('DS-A11Y-02 finds segmented date and time fields', () => {
        for (const type of ['date', 'time', 'datetime-local', 'month', 'week']) {
            expect(segmentedFieldHits(`<Field type="${type}" />`).map((hit) => hit.rule)).toEqual(['DS-A11Y-02']);
        }
        expect(segmentedFieldHits("<Field type={'datetime-local'} />")).toHaveLength(1);
        expect(segmentedFieldHits('<Field type="text" name="due_at" />')).toEqual([]);
        expect(segmentedFieldHits('// type="date" in a comment')).toEqual([]);
    });

    it('DS-TXT-03 and DS-TXT-04 find informal address and plain typography', () => {
        expect(textTableHits(['Hast du Zeit?', 'Laden...', 'Ein "Test"'])).toHaveLength(3);
        expect(textTableHits(['Suchen …', 'Keine Treffer für „{query}“.', 'Durchsuchen'])).toEqual([]);
    });

    it('DS-LAY-05 finds a page without a way to the statement, the privacy notice and the imprint', () => {
        expect(accessibilityLinkHits('export default function A() {}')).toHaveLength(1);
        expect(accessibilityLinkHits('A.layout = (page: ReactNode) => <Shell>{page}</Shell>;')).toEqual([]);
        expect(accessibilityLinkHits('<main><LegalLinks /></main>')).toEqual([]);
        expect(accessibilityLinkHits('<main><AccessibilityLink /></main>')).toHaveLength(1);
    });

    it('DS-FRM-02 finds an alert outside FieldError', () => {
        expect(alertHits('<p role="alert">{e}</p>', 'pages/a/Login.tsx').map((hit) => hit.rule)).toEqual(['DS-FRM-02']);
        expect(alertHits("<p role={'alert'}>{e}</p>", 'pages/a/Login.tsx')).toHaveLength(1);
        expect(alertHits('<p role="alert">{e}</p>', 'resources/js/ui/controls.tsx')).toEqual([]);
        expect(alertHits('<p role="status">{e}</p>', 'pages/a/Login.tsx')).toEqual([]);
    });

    it('DS-DOC-01 finds components missing from the design pages', () => {
        expect(
            undocumented('`Shell` and `ActionButton`', ['a/Shell.tsx', 'a/Badge.tsx'], 'export function ActionButton'),
        ).toEqual(['Badge']);
    });

    it('DS-DOC-01 counts a component named only on its own page', () => {
        expect(undocumented(designText('`Shell`', ['# `Badge`']), ['a/Shell.tsx', 'a/Badge.tsx'], '')).toEqual([]);
    });
});

describe('design rules: the web client', () => {
    const files = tsxFiles(ROOT);

    it('DS-COL-01..03 colours come from the roles and work in light and dark', () => {
        expect(report(colourHits, files)).toEqual([]);
    });

    it('DS-LAY-05 every page links the statement on accessibility, the privacy notice and the imprint', () => {
        const hits = tsxFiles(join(ROOT, 'pages')).flatMap((path) =>
            accessibilityLinkHits(readFileSync(path, 'utf8')).map(
                (hit) => `resources/js/${relative(ROOT, path)}: ${hit.rule} ${hit.what}`,
            ),
        );
        expect(hits).toEqual([]);
    });

    it('DS-FRM-02 field errors come from FieldError', () => {
        const hits = files.flatMap((path) =>
            alertHits(readFileSync(path, 'utf8'), path).map(
                (hit) => `resources/js/${relative(ROOT, path)}:${hit.line}: ${hit.rule} ${hit.what}`,
            ),
        );
        expect(hits).toEqual([]);
    });

    it('DS-TXT-01 no literal text in components', () => {
        expect(report(literalTextHits, files)).toEqual([]);
    });

    it('DS-CMP-04 dialogs are native and named', () => {
        expect(report(dialogHits, files)).toEqual([]);
    });

    it('DS-FRM-05 no field emptied without clearSent', () => {
        expect(report(emptiedFieldHits, files)).toEqual([]);
    });

    it('DS-A11Y-01 every scrolling element is focusable', () => {
        expect(report(scrollRegionHits, files)).toEqual([]);
    });

    it('DS-A11Y-02 no segmented date or time field', () => {
        expect(report(segmentedFieldHits, files)).toEqual([]);
    });

    it('DS-TXT-03 and DS-TXT-04 the text table uses "Sie" and German typography', () => {
        expect(textTableHits(leaves(de))).toEqual([]);
    });

    it('DS-DOC-01 every component is on the design pages', () => {
        const components = ['ui', 'shell', 'references'].flatMap((dir) => tsxFiles(join(ROOT, dir)));
        const controls = readFileSync(join(ROOT, 'ui/controls.tsx'), 'utf8');
        const pages = readdirSync(DESIGN_PAGES)
            .filter((name) => name.endsWith('.md') && name !== 'index.md')
            .map((name) => readFileSync(join(DESIGN_PAGES, name), 'utf8'));
        expect(undocumented(designText(readFileSync(DESIGN, 'utf8'), pages), components, controls)).toEqual([]);
    });

    it('DS-LAY-02 every page has a German tab title and one h1', () => {
        expect(report(pageHits, tsxFiles(join(ROOT, 'pages')))).toEqual([]);
    });
});
