import { mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { type BrowserContext, expect, test as base } from '@playwright/test';

import { account } from './account';

// One session per worker (okf/ops/testing.md, "E2E isolation"). The setup
// project creates one e2e account; every worker signs that account in on its
// own, so parallel workers never share a session. A shared session lost
// flashed validation errors to the other worker's next page load: a form
// error then never showed (references.spec.ts, PR 144, 1 in 20 local runs).
// Specs import `test` from here; a lint rule refuses it from @playwright/test.

const auth = resolve(dirname(fileURLToPath(import.meta.url)), '../.auth');

// Every test runs under the application's strict Content-Security-Policy
// (#272): a script, style, font, image or connection the policy blocks is a
// console error in the browser, and the test fails on it, whichever page,
// tab or popup of the test's context it came from.
export const CSP_VIOLATION = /Content.Security.Policy/i;

// Duplicate candidates (okf/requirements/acceptance.md): every test records
// the pages and calls it makes to the application, method and path with ids
// as `:n`, also in contexts it opens itself. `cargo xtask requirement-results`
// reads the sequence from the JSON report and warns about two tests with
// (nearly) the same one: a test written twice because its tag was missing.
export const SEQUENCE = 'request-sequence';

export function step(method: string, url: string, origin: string): string | undefined {
    if (!url.startsWith(origin)) return undefined;
    const path = new URL(url).pathname.replace(/\/\d+(?=\/|$)/g, '/:n');
    return `${method} ${path}`;
}

export const test = base.extend<{ cspGuard: void; sequence: void }, { workerStorageState: string }>({
    sequence: [
        async ({ context, browser, baseURL }, use, testInfo) => {
            const steps: string[] = [];
            const origin = new URL(baseURL ?? 'http://127.0.0.1:8000').origin;
            const watch = (watched: BrowserContext) =>
                watched.on('request', (request) => {
                    if (!['document', 'fetch', 'xhr'].includes(request.resourceType())) return;
                    const entry = step(request.method(), request.url(), origin);
                    if (entry) steps.push(entry);
                });
            watch(context);
            const newContext = browser.newContext.bind(browser);
            browser.newContext = async (...options) => {
                const opened = await newContext(...options);
                watch(opened);
                return opened;
            };
            await use();
            browser.newContext = newContext;
            testInfo.annotations.push({ type: SEQUENCE, description: steps.join(' > ') });
        },
        { auto: true },
    ],

    cspGuard: [
        async ({ context }, use) => {
            const violations: string[] = [];
            context.on('console', (message) => {
                if (CSP_VIOLATION.test(message.text())) violations.push(message.text());
            });
            await use();
            expect(violations, 'Content-Security-Policy violations').toEqual([]);
        },
        { auto: true },
    ],
    storageState: ({ workerStorageState }, use) => use(workerStorageState),
    workerStorageState: [
        async ({ browser }, use, workerInfo) => {
            const file = join(auth, `session-${workerInfo.project.name}-${workerInfo.parallelIndex}.json`);
            mkdirSync(auth, { recursive: true });
            const page = await browser.newPage({
                storageState: undefined,
                baseURL: workerInfo.project.use.baseURL,
            });
            const { email, password } = account();
            await page.goto('/login');
            await page.getByLabel('E-Mail-Adresse').fill(email);
            await page.getByLabel('Passwort').fill(password);
            await page.getByRole('button', { name: 'Anmelden' }).click();
            await expect(page).not.toHaveURL(/\/login$/);
            await page.context().storageState({ path: file });
            await page.close();
            await use(file);
        },
        { scope: 'worker' },
    ],
});

export { expect };
