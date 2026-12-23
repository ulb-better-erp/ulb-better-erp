/**
 * The test-env UI bridge (okf/ai-control/ui-bridge.md, AIC-01..03, issue #189).
 *
 * Installed only when the client is built with `VITE_TEST_ENV=1` (see `app.tsx`); the release
 * bundle must not contain it (CI step "No UI bridge in the release build"). The AI driver calls
 * only these functions: it never sends selectors or JavaScript, and never parses HTML.
 */
import type { UiRegistry } from './registry';
import { commands } from '../http/command';

export const SCHEMA = 1;

export interface PageInfo {
    component: string;
    url: string;
    props: Record<string, unknown>;
}

export interface ActionState {
    id: string;
    label: string;
    kind: string;
    enabled: boolean;
    reason?: string;
    on?: boolean;
    href?: string;
    visible: boolean;
}

export interface FieldState {
    id: string;
    label: string;
    type: string;
    required: boolean;
    /** Password values are never returned, only whether one is set. */
    value: string;
    error: string | null;
    editable: boolean;
    visible: boolean;
}

export interface UiState {
    schema: typeof SCHEMA;
    page: { component: string; url: string; title: string };
    user: string | null;
    zone: string | null;
    busy: boolean;
    actions: ActionState[];
    fields: FieldState[];
    messages: { kind: 'status' | 'alert'; text: string }[];
    dialogs: { title: string }[];
}

export type Refusal = 'unknown' | 'disabled' | 'not_visible' | 'not_editable' | 'covered' | 'timeout';
/** Where a trusted pointer click (driver) has to land, or why it must not happen. */
export type Target =
    | { ok: true; x: number; y: number }
    | { ok: false; refused: Refusal; reason?: string; state: UiState };

export type Outcome = { ok: true; state: UiState } | { ok: false; refused: Refusal; reason?: string; state: UiState };

/** What the bridge needs from the document; a fake in unit tests. */
export interface Host {
    title(): string;
    messages(): { kind: 'status' | 'alert'; text: string }[];
    dialogs(): { title: string }[];
    visible(element: Element): boolean;
    setValue(element: Element, value: string): void;
    /** Scrolls the element into view; its centre in viewport pixels and whether another element covers it. */
    locate(element: Element): { x: number; y: number; covered: boolean };
    /** Resolves after the next paint. */
    frame(): Promise<void>;
}

export class Bridge {
    private page: PageInfo = { component: '', url: '', props: {} };
    private inFlight = 0;

    constructor(
        private readonly registry: UiRegistry,
        private readonly host: Host,
    ) {}

    navigated(page: PageInfo): void {
        this.page = page;
    }

    started(): void {
        this.inFlight++;
    }

    finished(): void {
        this.inFlight = Math.max(0, this.inFlight - 1);
    }

    state(): UiState {
        const visible = (element: Element | null) =>
            element !== null && element.isConnected && this.host.visible(element);
        const auth = this.page.props.auth as { user?: { name?: unknown } | null } | undefined;
        const zone = this.page.props.zone;
        return {
            schema: SCHEMA,
            page: { component: this.page.component, url: this.page.url, title: this.host.title() },
            user: typeof auth?.user?.name === 'string' ? auth.user.name : null,
            zone: typeof zone === 'string' ? zone : null,
            busy: this.inFlight > 0,
            actions: this.registry.actions.list().map(({ spec, element }) => {
                const action: ActionState = {
                    id: spec.id,
                    label: spec.label,
                    kind: spec.kind,
                    enabled: spec.disabledReason === null,
                    visible: visible(element),
                };
                if (spec.disabledReason !== null) action.reason = spec.disabledReason;
                if (spec.on !== undefined) action.on = spec.on;
                if (spec.href !== undefined) action.href = spec.href;
                return action;
            }),
            fields: this.registry.fields.list().map(({ spec, element }) => {
                const input = element as HTMLInputElement | null;
                const raw = input?.value ?? '';
                return {
                    id: spec.id,
                    label: spec.label,
                    type: spec.type,
                    required: spec.required,
                    value: spec.type === 'password' ? (raw === '' ? '' : '<set>') : raw,
                    error: spec.error,
                    editable: input !== null && !input.disabled && !input.readOnly,
                    visible: visible(element),
                };
            }),
            messages: this.host.messages(),
            dialogs: this.host.dialogs(),
        };
    }

    /** Waits until no request is in flight and two frames have painted; `false` on timeout. */
    async waitIdle(timeoutMs = 10_000): Promise<boolean> {
        const deadline = Date.now() + timeoutMs;
        let quiet = 0;
        while (quiet < 2) {
            if (Date.now() > deadline) return false;
            await this.host.frame();
            quiet = this.inFlight === 0 ? quiet + 1 : 0;
        }
        return true;
    }

    /**
     * The checks of `press`/`fill` without acting: the driver then clicks with a real (trusted)
     * pointer at the returned point, so Event Timing (INP) sees it and an overlay is found.
     */
    target(kind: 'action' | 'field', id: string): Target {
        const entry = kind === 'action' ? this.registry.actions.find(id) : this.registry.fields.find(id);
        if (entry === undefined) return this.refuse('unknown');
        if ('disabledReason' in entry.spec && entry.spec.disabledReason !== null) {
            return this.refuse('disabled', entry.spec.disabledReason);
        }
        const element = entry.element;
        if (element === null || !element.isConnected || !this.host.visible(element)) return this.refuse('not_visible');
        const input = element as HTMLInputElement;
        if (kind === 'field' && (input.disabled || input.readOnly)) return this.refuse('not_editable');
        const { x, y, covered } = this.host.locate(element);
        if (covered) return this.refuse('covered');
        return { ok: true, x, y };
    }

    async press(id: string): Promise<Outcome> {
        const entry = this.registry.actions.find(id);
        if (entry === undefined) return this.refuse('unknown');
        if (entry.spec.disabledReason !== null) return this.refuse('disabled', entry.spec.disabledReason);
        const element = entry.element;
        if (element === null || !element.isConnected || !this.host.visible(element)) return this.refuse('not_visible');
        // A real click: an overlay or a broken handler shows up as a finding (decision 4).
        (element as HTMLElement).click();
        return this.settle();
    }

    async fill(id: string, value: string): Promise<Outcome> {
        const entry = this.registry.fields.find(id);
        if (entry === undefined) return this.refuse('unknown');
        const element = entry.element as HTMLInputElement | null;
        if (element === null || !element.isConnected || !this.host.visible(element)) return this.refuse('not_visible');
        if (element.disabled || element.readOnly) return this.refuse('not_editable');
        this.host.setValue(element, value);
        return this.settle();
    }

    private async settle(): Promise<Outcome> {
        const idle = await this.waitIdle();
        return idle ? { ok: true, state: this.state() } : this.refuse('timeout');
    }

    private refuse(
        refused: Refusal,
        reason?: string,
    ): { ok: false; refused: Refusal; reason?: string; state: UiState } {
        const outcome: { ok: false; refused: Refusal; reason?: string; state: UiState } = {
            ok: false,
            refused,
            state: this.state(),
        };
        if (reason !== undefined) outcome.reason = reason;
        return outcome;
    }
}

/** The browser host: reads only roles the page sets on purpose, never markup structure. */
export function browserHost(doc: Document, win: Window): Host {
    const text = (element: Element) => (element.textContent ?? '').replace(/\s+/g, ' ').trim();
    const shown = (element: Element) =>
        element.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true }) ?? true;
    return {
        title: () => doc.title,
        messages: () =>
            [...doc.querySelectorAll('[role="status"], [role="alert"]')]
                .filter((element) => shown(element) && text(element) !== '')
                .map((element) => ({
                    kind: element.getAttribute('role') === 'alert' ? ('alert' as const) : ('status' as const),
                    text: text(element),
                })),
        dialogs: () =>
            [...doc.querySelectorAll('dialog[open]')].map((dialog) => {
                const labelledBy = dialog.getAttribute('aria-labelledby');
                const label = labelledBy === null ? null : doc.getElementById(labelledBy);
                return { title: label === null ? (dialog.getAttribute('aria-label') ?? '') : text(label) };
            }),
        visible: shown,
        setValue: (element, value) => {
            // React tracks the value through the prototype setter; a plain assignment is lost.
            // The setter of the element's own class, found on its prototype chain: another class's setter
            // throws on it (`<textarea>`, #49), so every field kind works without a list here.
            let owner: object | null = Object.getPrototypeOf(element);
            while (owner !== null && Object.getOwnPropertyDescriptor(owner, 'value')?.set === undefined)
                owner = Object.getPrototypeOf(owner);
            if (owner !== null) Object.getOwnPropertyDescriptor(owner, 'value')?.set?.call(element, value);
            element.dispatchEvent(new Event('input', { bubbles: true }));
            element.dispatchEvent(new Event('change', { bubbles: true }));
        },
        frame: () => new Promise((resolve) => win.requestAnimationFrame(() => resolve())),
        locate: (element) => {
            element.scrollIntoView({ block: 'center', inline: 'center' });
            const box = element.getBoundingClientRect();
            const x = box.left + box.width / 2;
            const y = box.top + box.height / 2;
            const top = doc.elementFromPoint(x, y);
            return { x, y, covered: top === null || !(top === element || element.contains(top)) };
        },
    };
}

export interface UiBridgeApi {
    schema: typeof SCHEMA;
    state(): UiState;
    press(id: string): Promise<Outcome>;
    fill(id: string, value: string): Promise<Outcome>;
    waitIdle(timeoutMs?: number): Promise<boolean>;
    target(kind: 'action' | 'field', id: string): Target;
}

interface RouterEvents {
    on(type: 'navigate', callback: (event: CustomEvent<{ page: PageInfo }>) => void): VoidFunction;
    on(type: 'start' | 'finish', callback: () => void): VoidFunction;
}

/** Wires the bridge to the Inertia router and puts it on `window.__ulbUi`. Call before the app starts. */
export function installBridge(win: Window & { __ulbUi?: UiBridgeApi }, router: RouterEvents, registry: UiRegistry) {
    const bridge = new Bridge(registry, browserHost(win.document, win));
    router.on('navigate', (event) => bridge.navigated(event.detail.page));
    router.on('start', () => bridge.started());
    router.on('finish', () => bridge.finished());
    commands.addEventListener('start', () => bridge.started());
    commands.addEventListener('finish', () => bridge.finished());
    win.__ulbUi = {
        schema: SCHEMA,
        state: () => bridge.state(),
        press: (id) => bridge.press(id),
        fill: (id, value) => bridge.fill(id, value),
        waitIdle: (timeoutMs) => bridge.waitIdle(timeoutMs),
        target: (kind, id) => bridge.target(kind, id),
    };
}
