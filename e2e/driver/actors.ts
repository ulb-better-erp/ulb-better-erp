import { appendFileSync, mkdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { type Browser, type BrowserContext, chromium, devices, type Page } from '@playwright/test';

import { type Account, createAccount } from './accounts.ts';
import AxeBuilder from '@axe-core/playwright';

import { awaitBridge, fillTrusted, type Outcome, pressTrusted, uiState, type UiState } from './bridge.ts';
import { checkBaseUrl, resolvePath } from './target.ts';

// Actors of the MCP driver (issue #190): one browser context each. Interaction goes only through
// the UI bridge; Playwright hosts the browser and takes screenshots (AIC-03, AIC-04).

export type Persona = 'guest' | 'staff' | 'org-admin';
export type Device = 'desktop' | 'phone';

interface Actor {
    id: string;
    persona: Persona;
    context: BrowserContext;
    page: Page;
    problems: string[];
    /** The app's own document and XHR/fetch responses: method, path and duration in ms. */
    server: ServerTiming[];
}

/** Lab values of one actor (okf/ai-control/ux-metrics.md): worst LCP, INP and CLS seen. */
export interface Vitals {
    lcpMs: number | null;
    inpMs: number | null;
    cls: number | null;
}

export interface ServerTiming {
    request: string;
    ms: number;
}

export interface AxeViolation {
    id: string;
    impact: string;
    nodes: number;
}

// web-vitals runs in the page from the start of every document; values are kept on window.
const VITALS = `${readFileSync(join(dirname(createRequire(import.meta.url).resolve('web-vitals')), 'web-vitals.iife.js'), 'utf8')}
;(() => {
    const v = (window.__ulbVitals = { lcp: null, inp: null, cls: null });
    const all = { reportAllChanges: true };
    webVitals.onLCP((m) => (v.lcp = Math.max(v.lcp ?? 0, m.value)), all);
    webVitals.onINP((m) => (v.inp = Math.max(v.inp ?? 0, m.value)), all);
    webVitals.onCLS((m) => (v.cls = Math.max(v.cls ?? 0, m.value)), all);
})();`;

const here = dirname(fileURLToPath(import.meta.url));

/** What the scenario runner, the crawler and the MCP server need from a host: a browser or none (headless.ts). */
export interface UiDriver {
    readonly host: 'browser' | 'headless';
    readonly journal: string;
    /** `account` signs in a given account (a demo person) instead of a fresh staff account. */
    open(persona: Persona, device: Device, account?: Account): Promise<{ actor: string; state: UiState }>;
    close(id: string): Promise<void>;
    state(id: string): Promise<UiState>;
    press(id: string, action: string): Promise<Outcome>;
    fill(id: string, field: string, value: string): Promise<Outcome>;
    navigate(id: string, path: string): Promise<UiState>;
    vitals(id: string): Promise<Vitals>;
    axe(id: string): Promise<AxeViolation[]>;
    serverTimes(id: string): ServerTiming[];
    problems(id: string): string[];
    shutdown(): Promise<void>;
}

export class Driver implements UiDriver {
    readonly host = 'browser' as const;
    // The promise, not the browser: parallel opens must share one launch, or a second browser leaks
    // and keeps the process alive.
    private browser: Promise<Browser> | undefined;
    private readonly actors = new Map<string, Actor>();
    private next = 1;
    readonly base: URL;
    readonly journal: string;

    constructor(
        baseUrl = process.env.BASE_URL ?? 'http://127.0.0.1:8000',
        runId = new Date().toISOString().replace(/[:.]/g, '-'),
    ) {
        this.base = checkBaseUrl(baseUrl);
        this.journal = join(resolve(here, '../runs'), runId, 'journal.jsonl');
    }

    /** Browsers launched so far; one per driver (tests/scenarios.spec.ts). */
    launches = 0;

    private launch(): Promise<Browser> {
        const executablePath = process.env.PW_CHROMIUM_PATH;
        if (this.browser === undefined) this.launches++;
        this.browser ??= chromium.launch({
            headless: process.env.ULB_DRIVER_HEADED !== '1',
            ...(executablePath ? { executablePath } : {}),
        });
        return this.browser;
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
            `${JSON.stringify({ at: new Date().toISOString(), tool, actor, args, outcome })}\n`,
        );
    }

    async open(persona: Persona, device: Device, given?: Account): Promise<{ actor: string; state: UiState }> {
        const browser = await this.launch();
        const context = await browser.newContext({
            ...(device === 'phone' ? devices['Pixel 7'] : devices['Desktop Chrome']),
            baseURL: this.base.href,
            // Explicitly empty: inside a Playwright test run, contexts would otherwise inherit the
            // project's signed-in storage state, and a guest would not be a guest.
            storageState: { cookies: [], origins: [] },
        });
        await context.addInitScript({ content: VITALS });
        const page = await context.newPage();
        const problems: string[] = [];
        const server: ServerTiming[] = [];
        page.on('requestfinished', (request) => {
            if (!request.url().startsWith(this.base.origin)) return;
            if (!['document', 'xhr', 'fetch'].includes(request.resourceType())) return;
            const timing = request.timing();
            if (timing.responseEnd > 0) {
                server.push({
                    request: `${request.method()} ${new URL(request.url()).pathname}`,
                    ms: timing.responseEnd,
                });
            }
        });
        page.on('console', (message) => {
            if (message.type() === 'error') problems.push(`console: ${message.text()}`);
        });
        page.on('pageerror', (error) => problems.push(`page error: ${error.message}`));
        page.on('requestfailed', (request) => problems.push(`request failed: ${request.method()} ${request.url()}`));
        page.on('response', (response) => {
            if (response.status() >= 500)
                problems.push(`HTTP ${response.status()}: ${response.request().method()} ${response.url()}`);
        });
        const id = `actor-${this.next++}`;
        const actor: Actor = { id, persona, context, page, problems, server };
        this.actors.set(id, actor);
        try {
            const response = await page.goto(resolvePath(this.base, '/login'));
            // The bridge is the attestation of a test-env build: without it the driver refuses.
            await awaitBridge(page, response, problems);
            if (persona !== 'guest') {
                const account = given ?? createAccount('driver', persona === 'org-admin');
                await fillTrusted(page, 'login.email', account.email);
                await fillTrusted(page, 'login.password', account.password);
                const signedIn = await pressTrusted(page, 'login.submit');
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
        const state = await uiState(page);
        this.log('actor_open', id, { persona, device }, { ok: true, page: state.page.component });
        return { actor: id, state };
    }

    async close(id: string): Promise<void> {
        const actor = this.actor(id);
        this.actors.delete(id);
        await actor.context.close();
        this.log('actor_close', id, {}, { ok: true });
    }

    async state(id: string): Promise<UiState> {
        return uiState(this.actor(id).page);
    }

    async press(id: string, action: string): Promise<Outcome> {
        const outcome = await pressTrusted(this.actor(id).page, action);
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
        const type = (await uiState(actor.page)).fields.find((entry) => entry.id === field)?.type;
        const outcome = await fillTrusted(actor.page, field, value);
        // Password values never enter the journal; a replay of such a step needs a new account.
        this.log(
            'ui_fill',
            id,
            { field, value: type === 'password' ? '<redacted>' : value },
            {
                ok: outcome.ok,
                refused: outcome.refused,
                page: outcome.state.page.component,
            },
        );
        return outcome;
    }

    async navigate(id: string, path: string): Promise<UiState> {
        const actor = this.actor(id);
        await actor.page.goto(resolvePath(this.base, path));
        const state = await uiState(actor.page);
        this.log('ui_navigate', id, { path }, { ok: true, page: state.page.component });
        return state;
    }

    async screenshot(id: string, fullPage: boolean): Promise<Buffer> {
        return this.actor(id).page.screenshot({ fullPage });
    }

    /** Worst LCP, INP and CLS of the current document; the runner keeps the worst over a run. */
    async vitals(id: string): Promise<Vitals> {
        const raw = await this.actor(id).page.evaluate(
            () =>
                (window as unknown as { __ulbVitals?: { lcp: number | null; inp: number | null; cls: number | null } })
                    .__ulbVitals,
        );
        return { lcpMs: raw?.lcp ?? null, inpMs: raw?.inp ?? null, cls: raw?.cls ?? null };
    }

    /** axe-core with the WCAG 2.0 to 2.2 A and AA rules on the current page. */
    async axe(id: string): Promise<AxeViolation[]> {
        const results = await new AxeBuilder({ page: this.actor(id).page })
            .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
            .analyze();
        return results.violations.map((v) => ({ id: v.id, impact: v.impact ?? 'unknown', nodes: v.nodes.length }));
    }

    /** Server response durations since the last call. */
    serverTimes(id: string): ServerTiming[] {
        return this.actor(id).server.splice(0);
    }

    problems(id: string): string[] {
        const actor = this.actor(id);
        return actor.problems.splice(0);
    }

    async shutdown(): Promise<void> {
        for (const id of this.actors.keys()) await this.close(id);
        const browser = this.browser;
        this.browser = undefined;
        await (await browser)?.close();
    }
}
