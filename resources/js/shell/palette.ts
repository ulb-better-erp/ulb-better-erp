import type { ActionSpec } from '../ui/registry';

/**
 * The command palette's logic (#285, okf/design/components/command-palette.md): which entries it offers, how a typed
 * text finds them and in which order. Commands are the enabled actions of the page as the UI registry
 * knows them (so every bundle's buttons and the settings switches are in without a list), pages are its
 * links, items come from the server's search (`GET /api/search`, only records the person may open).
 */

export type PaletteGroup = 'commands' | 'pages' | 'items';

/** The groups in the order shown: commands before pages and items (as Obsidian sorts commands and files). */
export const GROUPS: readonly PaletteGroup[] = ['commands', 'pages', 'items'];

export type Target = { press: string } | { visit: string };

export interface PaletteEntry {
    /** Unique in the palette; the UI ID of the entry is `palette.entry:<uiKey(key)>`. */
    key: string;
    group: PaletteGroup;
    label: string;
    /** Shown after the label: the kind of an item (`Anfragen`), the state of a switch. */
    detail: string | null;
    target: Target;
}

/** Text typed first to show commands only (as in VS Code). */
export const COMMAND_PREFIX = '>';
/** Entries shown per group; more need a longer text. */
export const PER_GROUP = 8;
/** The server finds nothing for less (`MIN_QUERY_CHARS` in src/registry/search.rs). */
export const MIN_SERVER_CHARS = 2;

/** IDs that are the palette itself or would only reopen it. */
function own(id: string): boolean {
    return id.startsWith('palette.') || id === 'shell.palette';
}

/**
 * The page's actions as palette entries: enabled, visible ones only (a hidden or disabled control is no
 * command anyone could run). Links become pages (once per target), the rest commands. Switches name their
 * state, so "Dunkles Design" says whether it is on.
 */
export function entriesOf(
    actions: readonly ActionSpec[],
    shown: (id: string) => boolean,
    texts: { on: string; off: string },
    navigation: readonly { label: string; href: string }[] = [],
): PaletteEntry[] {
    const entries: PaletteEntry[] = [];
    const targets = new Set<string>();
    // The shell's navigation first and always: on a phone its menu is closed, and its links are not mounted.
    for (const link of navigation) {
        if (targets.has(link.href)) continue;
        targets.add(link.href);
        entries.push({
            key: `page:${link.href}`,
            group: 'pages',
            label: link.label,
            detail: null,
            target: { visit: link.href },
        });
    }
    for (const action of actions) {
        if (own(action.id) || action.disabledReason !== null || !shown(action.id)) continue;
        if (action.kind === 'link' && action.href !== undefined) {
            if (targets.has(action.href)) continue;
            targets.add(action.href);
            entries.push({
                key: `page:${action.href}`,
                group: 'pages',
                label: action.label,
                detail: null,
                target: { visit: action.href },
            });
        } else if (action.kind !== 'submit') {
            entries.push({
                key: `command:${action.id}`,
                group: 'commands',
                label: action.label,
                detail: action.kind === 'switch' ? (action.on ? texts.on : texts.off) : null,
                target: { press: action.id },
            });
        }
    }
    return entries;
}

export interface SearchGroup {
    group: string;
    /** `class` is the confidentiality class of a classed artefact (CLS-02.14), else null. */
    hits: { title: string; href: string; class?: string | null }[];
}

/** The server's hits as items, the source's heading as detail. */
export function itemsOf(groups: readonly SearchGroup[]): PaletteEntry[] {
    return groups.flatMap((group) =>
        group.hits.map((hit) => ({
            key: `item:${hit.href}`,
            group: 'items' as const,
            label: hit.title,
            detail: group.group,
            target: { visit: hit.href },
        })),
    );
}

/** What was typed: the search text, and whether only commands are wanted. */
export function parse(input: string): { text: string; commandsOnly: boolean } {
    const trimmed = input.trimStart();
    if (trimmed.startsWith(COMMAND_PREFIX)) return { text: trimmed.slice(1).trim(), commandsOnly: true };
    return { text: input.trim(), commandsOnly: false };
}

const fold = (text: string) => text.toLocaleLowerCase('de').normalize('NFD').replace(/\p{M}/gu, '');

/**
 * How well `text` matches `query` as in VS Code's quick open: every character of the query appears in
 * order (case and accents ignored); `null` when not. Higher is better: a match at the start of the text or
 * of a word, and runs of characters in a row, count more; a longer text counts a little less.
 */
export function score(query: string, text: string): number | null {
    const q = fold(query).replace(/\s+/g, '');
    if (q === '') return 0;
    const t = fold(text);
    let total = 0;
    let at = 0;
    let previous = -2;
    for (const char of q) {
        const found = t.indexOf(char, at);
        if (found < 0) return null;
        const wordStart = found === 0 || /[\s\-_/.:(]/.test(t[found - 1] ?? '');
        total += 1 + (wordStart ? 8 : 0) + (found === previous + 1 ? 5 : 0) + (found === 0 ? 4 : 0);
        previous = found;
        at = found + 1;
    }
    return total - t.length / 100;
}

/** The entries that match, grouped in `GROUPS` order, best first, at most `PER_GROUP` per group. */
export function rank(entries: readonly PaletteEntry[], input: string): PaletteEntry[] {
    const { text, commandsOnly } = parse(input);
    const scored = entries
        .filter((entry) => !commandsOnly || entry.group === 'commands')
        // Items are matched by the server, also by fields the label does not show (a catalog entity's name):
        // never dropped here, and kept in the server's order.
        .map((entry, order) => ({ entry, order, score: entry.group === 'items' ? 0 : score(text, entry.label) }))
        .filter(
            (candidate): candidate is { entry: PaletteEntry; order: number; score: number } => candidate.score !== null,
        )
        .sort((a, b) =>
            a.entry.group === 'items' && b.entry.group === 'items'
                ? a.order - b.order
                : b.score - a.score || a.order - b.order,
        );
    return GROUPS.flatMap((group) =>
        scored.filter((candidate) => candidate.entry.group === group).slice(0, PER_GROUP),
    ).map((candidate) => candidate.entry);
}

/** The server is asked only for a text that can find something and not for commands. */
export function serverText(input: string): string | null {
    const { text, commandsOnly } = parse(input);
    return commandsOnly || text.length < MIN_SERVER_CHARS ? null : text;
}

/** The next active entry for an arrow key: down and up wrap around. */
export function move(active: number, count: number, key: 'ArrowDown' | 'ArrowUp'): number {
    if (count === 0) return -1;
    if (key === 'ArrowDown') return active + 1 >= count ? 0 : active + 1;
    return active <= 0 ? count - 1 : active - 1;
}
