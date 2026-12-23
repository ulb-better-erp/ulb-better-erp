import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

/**
 * DS-PERF-01 (#229, okf/design/checks.md): the JavaScript and CSS the browser loads before the first
 * page are summed gzip-compressed from the Vite manifest and held to `budgets.json`. Budgets only fall:
 * against the base branch's file a raised budget fails (ratchet).
 *
 * `node resources/js/build/web-size.ts [--build public/build] [--budgets budgets.json] [--base base-budgets.json]`
 */

export interface ManifestChunk {
    file: string;
    isEntry?: boolean;
    imports?: string[];
    css?: string[];
}
export type Manifest = Record<string, ManifestChunk>;

export const ENTRY = 'resources/js/app.tsx';
export const KEYS = { js: 'web_entry_js_gzip_bytes', css: 'web_css_gzip_bytes' } as const;

/** The chat app (CHT-11.5) is its own entry with its own JavaScript budget; its CSS is held to the same one. */
export const CHAT_APP_ENTRY = 'resources/js/chat-app.tsx';
export const CHAT_APP_KEYS = { js: 'chat_app_entry_js_gzip_bytes', css: KEYS.css } as const;

/** The files loaded with the entry: its chunk, its static imports (transitively), and their CSS. */
export function entryFiles(manifest: Manifest, entry = ENTRY): { js: string[]; css: string[] } {
    if (!manifest[entry]) throw new Error(`manifest has no entry ${entry}`);
    const seen = new Set<string>();
    const visit = (key: string) => {
        if (seen.has(key)) return;
        const chunk = manifest[key];
        if (!chunk) throw new Error(`manifest has no chunk ${key}`);
        seen.add(key);
        for (const imported of chunk.imports ?? []) visit(imported);
    };
    visit(entry);
    const chunks = [...seen].map((key) => manifest[key]!);
    return {
        js: chunks.map((chunk) => chunk.file),
        css: [...new Set(chunks.flatMap((chunk) => chunk.css ?? []))],
    };
}

export function gzipBytes(content: Buffer | string): number {
    return gzipSync(content, { level: 9 }).length;
}

/** Problems of measured sizes against the budgets; each names both numbers. */
export function budgetProblems(
    sizes: { js: number; css: number },
    budgets: Record<string, unknown>,
    keys: { js: string; css: string } = KEYS,
): string[] {
    const problems: string[] = [];
    for (const kind of ['js', 'css'] as const) {
        const budget = budgets[keys[kind]];
        if (typeof budget !== 'number' || !Number.isInteger(budget) || budget <= 0) {
            problems.push(`budgets.json: \`${keys[kind]}\` must be a positive whole number`);
        } else if (sizes[kind] > budget) {
            problems.push(
                `DS-PERF-01: ${kind === 'js' ? 'entry JavaScript' : 'CSS'} is ${sizes[kind]} bytes gzip, budget ${budget} (${keys[kind]})`,
            );
        }
    }
    return problems;
}

/** Ratchet: a budget may only fall against the base branch; a key missing on the base is new. */
export function ratchetProblems(head: Record<string, unknown>, base: Record<string, unknown>): string[] {
    return [...Object.values(KEYS), CHAT_APP_KEYS.js].flatMap((key) =>
        typeof base[key] === 'number' && typeof head[key] === 'number' && head[key] > base[key]
            ? [
                  `DS-PERF-01: ${key} raised from ${base[key]} to ${head[key]}; budgets only fall, loosening needs the owner`,
              ]
            : [],
    );
}

function main(argv: string[]): number {
    const option = (name: string, fallback?: string) => {
        const index = argv.indexOf(`--${name}`);
        return index >= 0 ? argv[index + 1] : fallback;
    };
    const build = option('build', 'public/build')!;
    const budgets = JSON.parse(readFileSync(option('budgets', 'budgets.json')!, 'utf8')) as Record<string, unknown>;
    const manifest = JSON.parse(readFileSync(join(build, 'manifest.json'), 'utf8')) as Manifest;
    const files = entryFiles(manifest);
    const size = (list: string[]) => list.reduce((sum, file) => sum + gzipBytes(readFileSync(join(build, file))), 0);
    const sizes = { js: size(files.js), css: size(files.css) };
    console.log(
        `entry JavaScript ${sizes.js} bytes gzip (budget ${String(budgets[KEYS.js])}), CSS ${sizes.css} bytes gzip (budget ${String(budgets[KEYS.css])})`,
    );
    const problems = budgetProblems(sizes, budgets);
    const chatFiles = entryFiles(manifest, CHAT_APP_ENTRY);
    const chatSizes = { js: size(chatFiles.js), css: size(chatFiles.css) };
    console.log(
        `chat app JavaScript ${chatSizes.js} bytes gzip (budget ${String(budgets[CHAT_APP_KEYS.js])}), CSS ${chatSizes.css} bytes gzip`,
    );
    problems.push(...budgetProblems(chatSizes, budgets, CHAT_APP_KEYS).map((problem) => `chat app: ${problem}`));
    const base = option('base');
    if (base)
        problems.push(...ratchetProblems(budgets, JSON.parse(readFileSync(base, 'utf8')) as Record<string, unknown>));
    for (const problem of problems) console.error(`::error::${problem}`);
    return problems.length === 0 ? 0 : 1;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) process.exitCode = main(process.argv.slice(2));
