/**
 * The page registry of interactive controls (okf/ai-control/ui-bridge.md, AIC-01, AIC-02).
 *
 * Every button, link and input of the web client registers here through the components of
 * `resources/js/ui/`. The registry is the single source of a control's state: the DOM `disabled`
 * attribute is derived from it, and the test-env bridge reads it instead of HTML.
 */

export type ActionKind = 'button' | 'submit' | 'link' | 'switch';

export interface ActionSpec {
    /** Stable ID `<area>.<name>`, optionally `:<key>` for one item of a list, e.g. `references.unlink:WI-12`. */
    id: string;
    /** The accessible name a person reads or hears. */
    label: string;
    kind: ActionKind;
    /** `null` = enabled. A disabled action always carries the reason a person would be told. */
    disabledReason: string | null;
    /** Switches and toggles: the current state (`aria-checked` / `aria-expanded`). */
    on?: boolean;
    /** Links: the target path. */
    href?: string;
}

export interface FieldSpec {
    id: string;
    label: string;
    /** HTML input type, or `select` / `textarea`. */
    type: string;
    required: boolean;
    /** The validation message shown next to the field, `null` when none. */
    error: string | null;
}

export interface Registration<S> {
    /** The ID after de-duplication (`id`, `id~2`, `id~3` in mount order). */
    readonly id: string;
    update(spec: S): void;
    dispose(): void;
}

interface Entry<S> {
    spec: S;
    element: () => Element | null;
}

const ID = /^[a-z][a-z0-9-]*(\.[a-z][a-zA-Z0-9-]*)+(:[A-Za-z0-9._-]+)?$/;

/**
 * Any text as the `:key` of a UI ID: letters, digits, `.` and `-` stay, every other character becomes
 * `_` and its code in hex with `_` after it, so two texts never give one key (`a:b` is `a_3a_b`). Keys
 * that come from data (a catalog reference `component:default/opac`, a URL) go through it;
 * `ui-ids.test.ts` checks that template slots of such fields do.
 */
export function uiKey(text: string): string {
    let key = '';
    for (const char of text) {
        key += /[A-Za-z0-9.-]/.test(char) ? char : `_${(char.codePointAt(0) ?? 0).toString(16)}_`;
    }
    return key === '' ? '_' : key;
}

/** Throws on an ID that breaks the naming rule; IDs are part of the bridge contract. */
export function checkId(id: string): void {
    if (!ID.test(id)) {
        throw new Error(`UI ID "${id}" must look like "area.name" or "area.name:key" (okf/ai-control/ui-bridge.md)`);
    }
}

function checkAction(spec: ActionSpec): void {
    checkId(spec.id);
    if (spec.label.trim() === '') throw new Error(`UI action "${spec.id}" has no label`);
    if (spec.disabledReason !== null && spec.disabledReason.trim() === '') {
        throw new Error(`UI action "${spec.id}" is disabled without a reason`);
    }
}

function checkField(spec: FieldSpec): void {
    checkId(spec.id);
    if (spec.label.trim() === '') throw new Error(`UI field "${spec.id}" has no label`);
}

class Table<S extends { id: string }> {
    private readonly entries = new Map<string, Entry<S>>();

    constructor(private readonly check: (spec: S) => void) {}

    register(spec: S, element: () => Element | null): Registration<S> {
        this.check(spec);
        let id = spec.id;
        for (let n = 2; this.entries.has(id); n++) id = `${spec.id}~${n}`;
        const entry: Entry<S> = { spec: { ...spec, id }, element };
        this.entries.set(id, entry);
        const entries = this.entries;
        const check = this.check;
        return {
            id,
            update(next: S) {
                check(next);
                entry.spec = { ...next, id };
            },
            dispose() {
                if (entries.get(id) === entry) entries.delete(id);
            },
        };
    }

    list(): { spec: S; element: Element | null }[] {
        return [...this.entries.values()].map((entry) => ({
            spec: entry.spec,
            element: entry.element(),
        }));
    }

    find(id: string): { spec: S; element: Element | null } | undefined {
        const entry = this.entries.get(id);
        return entry && { spec: entry.spec, element: entry.element() };
    }
}

export class UiRegistry {
    readonly actions = new Table<ActionSpec>(checkAction);
    readonly fields = new Table<FieldSpec>(checkField);
}

/** The one registry of this document; pages and the shell register into it while mounted. */
export const uiRegistry = new UiRegistry();
