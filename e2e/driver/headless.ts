import { appendFileSync, existsSync, mkdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { Browser, type BrowserContext, type BrowserPage, type IFetchInterceptor } from 'happy-dom';

import { type Account, createAccount } from './accounts.ts';
import type { AxeViolation, Device, Persona, ServerTiming, UiDriver, Vitals } from './actors.ts';
import type { Outcome, UiState } from './bridge.ts';
import { checkBaseUrl, resolvePath } from './target.ts';

// The headless host of the UI bridge (okf/ai-control/headless.md): the real web client and the real
// server, but no browser. happy-dom gives the document; the client runs as one classic script
// (`npm --prefix e2e run headless:build`, e2e/headless/vite.config.ts) because happy-dom cannot
// compile the minified ES modules of the shipped build. The agent sees only the bridge's state.

const here = dirname(fileURLToPath(import.meta.url));
export const CLIENT = resolve(here, '../.headless/client.js');
/** What happy-dom logs for a request of a replaced document (Fetch.onAsyncTaskManagerAbort). */
const TEARDOWN = 'AbortError: The operation was aborted.';
/** The path the rewritten documents load the client from; answered here, never sent to the server. */
export const CLIENT_PATH = '/__headless/client.js';

/**
 * Host shims (e2e/headless/shims.js): browser behaviour the client relies on that happy-dom lacks,
 * page-side code run before the client. Each has its reason there; a new one goes there, never into the app.
 */
const SHIMS = resolve(here, '../headless/shims.js');

/** The stylesheets the server's document links: the host inlines exactly these, as a browser loads them. */
export function stylesheets(html: string): string[] {
    return [...html.matchAll(/<link rel="stylesheet" href="([^"]+)"[^>]*>/g)].map((match) => match[1]!);
}

/**
 * The server's HTML with the shipped module scripts swapped for the headless client and the server's
 * own stylesheets inlined (`css`), so `hidden`, responsive and `sr-only` rules decide visibility as in
 * a browser. The page data (`data-page`) and the markup stay as the server sent them. `null` for an
 * HTML document that is not the web client (an error page of the framework): it stays as it is.
 */
export function rewriteDocument(html: string, css: string): string | null {
    const stripped = html
        .replace(/<script type="module"[^>]*><\/script>\s*/g, '')
        .replace(/<link rel="(?:modulepreload|stylesheet)"[^>]*>\s*/g, '');
    if (!/<script type="module"/.test(html)) return null;
    // `</style` cannot occur in compiled CSS; the guard keeps the inlined sheet from ending early.
    if (/<\/style/i.test(css)) throw new Error('the stylesheet contains </style');
    // Replacer functions: `$&` or `$'` in the CSS are text, not replacement patterns.
    return stripped
        .replace('</head>', () => `<style>${css}</style></head>`)
        .replace('</body>', () => `<script defer src="${CLIENT_PATH}"></script></body>`);
}

/**
 * Web storage that outlives a document, as in a browser tab: happy-dom gives every document its own,
 * so the first document's storage objects are handed on to each later one.
 */
function keep(win: object, stores: { local?: Storage; session?: Storage }) {
    const w = win as { localStorage: Storage; sessionStorage: Storage };
    stores.local ??= w.localStorage;
    stores.session ??= w.sessionStorage;
    Object.defineProperty(win, 'localStorage', { value: stores.local, configurable: true });
    Object.defineProperty(win, 'sessionStorage', { value: stores.session, configurable: true });
}

interface Actor {
    id: string;
    persona: Persona;
    context: BrowserContext;
    page: BrowserPage;
    problems: string[];
    server: ServerTiming[];
    /** Content type of each full (non-Inertia) response by URL: tells a download from a page. */
    documents: Map<string, string>;
}

type Win = {
    __ulbUi?: {
        state(): UiState;
        press(id: string): Promise<Outcome>;
        fill(id: string, value: string): Promise<Outcome>;
        waitIdle(timeoutMs?: number): Promise<boolean>;
    };
};

export class HeadlessDriver implements UiDriver {
    readonly host = 'headless' as const;
    private readonly actors = new Map<string, Actor>();
    private next = 1;
    readonly base: URL;
    readonly journal: string;
    private readonly client: string;
    /** The server's stylesheets by URL, fetched once per run. */
    private readonly sheets = new Map<string, Promise<string>>();

    constructor(
        baseUrl = process.env.BASE_URL ?? 'http://127.0.0.1:8000',
        runId = new Date().toISOString().replace(/[:.]/g, '-'),
    ) {
        this.base = checkBaseUrl(baseUrl);
        this.journal = join(resolve(here, '../runs'), runId, 'journal.jsonl');
        if (!existsSync(CLIENT)) {
            throw new Error(`no headless client at ${CLIENT}: run \`npm --prefix e2e run headless:build\``);
        }
        this.client = `${readFileSync(SHIMS, 'utf8')}\n${readFileSync(CLIENT, 'utf8')}`;
    }

    private actor(id: string): Actor {
        const actor = this.actors.get(id);
        if (actor === undefined) throw new Error(`unknown actor "${id}"; open one with actor_open`);
        return actor;
    }

    private log(
        tool: string,
        actor: string | null,
        args: unknown,
        outcome: { ok: boolean; refused?: string; page?: string },
    ) {
        mkdirSync(dirname(this.journal), { recursive: true });
        appendFileSync(
            this.journal,
            `${JSON.stringify({ at: new Date().toISOString(), host: this.host, tool, actor, args, outcome })}\n`,
        );
    }

    /**
     * One happy-dom browser per actor (the fetch interceptor is a browser setting): the client and
     * documents are swapped in, timings and failures recorded.
     */
    private context(problems: string[], server: ServerTiming[], documents: Map<string, string>): BrowserContext {
        const started = new WeakMap<object, number>();
        const stores: { local?: Storage; session?: Storage } = {};
        const origin = this.base.origin;
        const client = this.client;
        const sheets = this.sheets;
        const sheet = (href: string) => {
            const url = new URL(href, origin).href;
            if (!sheets.has(url)) {
                sheets.set(
                    url,
                    fetch(url).then((response) => {
                        if (!response.ok) throw new Error(`stylesheet ${href}: HTTP ${response.status}`);
                        return response.text();
                    }),
                );
            }
            return sheets.get(url)!;
        };
        const interceptor: IFetchInterceptor = {
            async beforeAsyncRequest({ request, window }) {
                const url = new URL(request.url);
                if (url.origin === origin && url.pathname === CLIENT_PATH) {
                    return new window.Response(client, { headers: { 'content-type': 'text/javascript' } });
                }
                started.set(request, performance.now());
            },
            async afterAsyncResponse({ request, response, window }) {
                const url = new URL(request.url);
                if (url.origin !== origin) return;
                const t0 = started.get(request);
                if (t0 !== undefined)
                    server.push({ request: `${request.method} ${url.pathname}`, ms: performance.now() - t0 });
                if (response.status >= 500) problems.push(`HTTP ${response.status}: ${request.method} ${request.url}`);
                if (request.headers.get('x-inertia') !== null) return;
                const type = response.headers.get('content-type') ?? '';
                documents.set(response.url || request.url, type);
                if (!type.startsWith('text/html')) return;
                const text = await response.text();
                const css = (await Promise.all(stylesheets(text).map(sheet))).join('\n');
                const html = rewriteDocument(text, css);
                if (html === null)
                    problems.push(`not the web client: HTTP ${response.status} ${request.method} ${request.url}`);
                return new window.Response(html ?? text, { status: response.status, headers: response.headers });
            },
        };
        const browser = new Browser({
            settings: {
                // The app's own client from this repository on a loopback server (checkBaseUrl).
                enableJavaScriptEvaluation: true,
                suppressInsecureJavaScriptEnvironmentWarning: true,
                disableCSSFileLoading: true,
                handleDisabledFileLoadingAsSuccess: true,
                navigator: { userAgent: 'ulb-headless' },
                fetch: { interceptor },
                // happy-dom gives every document new storage; a browser keeps it per origin for the tab.
                navigation: { beforeContentCallback: (win) => keep(win, stores) },
            },
        });
        return browser.defaultContext;
    }

    private win(actor: Actor): Window & Win {
        return actor.page.mainFrame.window as unknown as Window & Win;
    }

    /**
     * The bridge of the current document. Readiness from signals, never a clock (driver-readiness.spec.ts):
     * the client is a deferred script, so at the document's `load` event the bridge is there or never
     * will be. Not `waitUntilComplete`: the live connection keeps tasks open for good.
     */
    private async bridge(actor: Actor): Promise<NonNullable<Win['__ulbUi']>> {
        const ui = await this.loaded(actor);
        if (ui === undefined) {
            const seen = actor.problems.length > 0 ? ` (${actor.problems.join('; ')})` : '';
            throw new Error(`the page has no UI bridge${seen}`);
        }
        await ui.waitIdle();
        return ui;
    }

    /** The current document once loaded, and its bridge if it has one (a download has none). */
    private async loaded(actor: Actor): Promise<Win['__ulbUi']> {
        let win = this.win(actor);
        while (win.document.readyState !== 'complete') {
            // Its `load`, or the next document if this one is replaced first (a redirect): whichever comes.
            const loaded = new Promise<void>((resolve) =>
                win.addEventListener('load', () => resolve(), { once: true }),
            );
            await Promise.race([loaded, actor.page.mainFrame.waitForNavigation()]);
            win = this.win(actor);
        }
        return win.__ulbUi;
    }

    /**
     * A press or fill through the bridge. A full page load (sign-out, a plain anchor) replaces the
     * document while the bridge still waits for frames that will never come, so the press races the
     * frame's navigation; the new document's bridge gives the state. A download (a response that is
     * no page) leaves a browser on its page: the host goes back to it, as a reload.
     */
    private async act(actor: Actor, run: (ui: NonNullable<Win['__ulbUi']>) => Promise<Outcome>): Promise<Outcome> {
        const ui = await this.bridge(actor);
        const before = this.win(actor);
        const from = before.location.href;
        const acting = run(ui);
        const outcome = await Promise.race([acting, actor.page.mainFrame.waitForNavigation().then(() => null)]);
        // Same document (a hash change also counts as navigation): the press itself has the answer.
        if (this.win(actor) === before) return outcome ?? (await acting);
        const type = actor.documents.get(this.win(actor).location.href) ?? 'unknown';
        if ((await this.loaded(actor)) === undefined && !type.startsWith('text/html')) {
            await actor.page.goto(from);
            return { ok: true, state: (await this.bridge(actor)).state(), reason: `download (${type.split(';')[0]})` };
        }
        const state = (await this.bridge(actor)).state();
        return { ok: outcome?.ok ?? true, ...(outcome?.refused ? { refused: outcome.refused } : {}), state };
    }

    async open(persona: Persona, device: Device, given?: Account): Promise<{ actor: string; state: UiState }> {
        const problems: string[] = [];
        const server: ServerTiming[] = [];
        const documents = new Map<string, string>();
        const context = this.context(problems, server, documents);
        const page = context.newPage();
        page.setViewport(device === 'phone' ? { width: 412, height: 915 } : { width: 1280, height: 720 });
        page.virtualConsolePrinter.addEventListener('print', () => {
            for (const entry of page.virtualConsolePrinter.read()) {
                if (entry.type !== 'error') continue;
                const text = entry.message.map(String).join(' ');
                // happy-dom aborts the requests of a document it replaces and logs that; a browser drops them silently.
                if (text.startsWith(TEARDOWN)) continue;
                problems.push(`console: ${text.slice(0, 300)}`);
            }
        });
        const id = `actor-${this.next++}`;
        const actor: Actor = { id, persona, context, page, problems, server, documents };
        this.actors.set(id, actor);
        try {
            const response = await page.goto(resolvePath(this.base, '/login'));
            if (response !== null && !response.ok)
                throw new Error(`the app answered HTTP ${response.status} for /login`);
            const ui = await this.bridge(actor);
            if (persona === 'staff') {
                const account = given ?? createAccount('driver');
                await ui.fill('login.email', account.email);
                await ui.fill('login.password', account.password);
                const signedIn = await this.act(actor, (bridge) => bridge.press('login.submit'));
                if (signedIn.state.user === null) {
                    throw new Error(
                        given
                            ? `sign-in of ${given.email} failed (password file?)`
                            : 'sign-in of the new staff account failed',
                    );
                }
            }
        } catch (error) {
            await this.close(id);
            throw error;
        }
        const state = await this.state(id);
        this.log('actor_open', id, { persona, device }, { ok: true, page: state.page.component });
        return { actor: id, state };
    }

    async close(id: string): Promise<void> {
        const actor = this.actor(id);
        this.actors.delete(id);
        await actor.context.browser.close();
        this.log('actor_close', id, {}, { ok: true });
    }

    async state(id: string): Promise<UiState> {
        return (await this.bridge(this.actor(id))).state();
    }

    async press(id: string, action: string): Promise<Outcome> {
        const actor = this.actor(id);
        const outcome = await this.act(actor, (ui) => ui.press(action));
        this.log(
            'ui_press',
            id,
            { action },
            { ok: outcome.ok, refused: outcome.refused, page: outcome.state.page.component },
        );
        return outcome;
    }

    async fill(id: string, field: string, value: string): Promise<Outcome> {
        const actor = this.actor(id);
        const ui = await this.bridge(actor);
        const type = ui.state().fields.find((entry) => entry.id === field)?.type;
        const outcome = await this.act(actor, (bridge) => bridge.fill(field, value));
        this.log(
            'ui_fill',
            id,
            { field, value: type === 'password' ? '<redacted>' : value },
            { ok: outcome.ok, refused: outcome.refused, page: outcome.state.page.component },
        );
        return outcome;
    }

    async navigate(id: string, path: string): Promise<UiState> {
        const actor = this.actor(id);
        await actor.page.goto(resolvePath(this.base, path));
        const state = await this.state(id);
        this.log('ui_navigate', id, { path }, { ok: true, page: state.page.component });
        return state;
    }

    /** No paint without a browser: lab values stay unmeasured ("–"), the browser host measures them. */
    async vitals(): Promise<Vitals> {
        return { lcpMs: null, inpMs: null, cls: null };
    }

    /** axe needs layout and colours; the browser host runs it. */
    async axe(): Promise<AxeViolation[]> {
        return [];
    }

    serverTimes(id: string): ServerTiming[] {
        return this.actor(id).server.splice(0);
    }

    problems(id: string): string[] {
        return this.actor(id).problems.splice(0);
    }

    async shutdown(): Promise<void> {
        for (const id of this.actors.keys()) await this.close(id);
    }
}
