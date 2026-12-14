import { readFileSync } from 'node:fs';

import { Driver, type Device } from '../driver/actors';
import type { UiState } from '../driver/bridge';
import { walk } from '../driver/clickpaths';
import { CLIENT_PATH, HeadlessDriver, rewriteDocument } from '../driver/headless';
import { expect, test } from './fixtures';

// The headless host (okf/ai-control/headless.md) must see what a browser sees: same page, title,
// controls with their state, fields, messages and dialogs. The parity test covers every page a fresh
// account reaches by clicks, so a page whose state differs without a browser fails here, whichever it is.

test('the document keeps its page data and markup; the shipped modules give way to the headless client', () => {
    const html =
        '<html><head><link rel="stylesheet" href="/build/a.css">\n<link rel="modulepreload" href="/build/b.js">\n' +
        '<script type="module" src="/build/app.js"></script>\n<title>T</title></head><body>' +
        '<script data-page="app" type="application/json">{"component":"Home"}</script><div id="app"></div></body></html>';
    const out = rewriteDocument(html, '.hidden{display:none}');
    expect(out).not.toContain('type="module"');
    expect(out).not.toContain('modulepreload');
    expect(out).not.toContain('/build/a.css');
    expect(out).toContain(
        '<script data-page="app" type="application/json">{"component":"Home"}</script><div id="app"></div>',
    );
    expect(out).toContain('<style>.hidden{display:none}</style></head>');
    // Deferred: it runs after the page data is parsed, and through the fetch interceptor.
    expect(out).toContain(`<script defer src="${CLIENT_PATH}"></script></body>`);
    expect(() => rewriteDocument('<html><body>no client</body></html>', '')).toThrow(/not the web client/);
    expect(() => rewriteDocument(html, 'a{}</style><script>')).toThrow(/<\/style/);
});

test('the frame clock shim is the only timer of the headless host, and it names its reason', () => {
    const shims = readFileSync(new URL('../headless/shims.js', import.meta.url), 'utf8');
    expect(shims.match(/setTimeout\(/g)).toHaveLength(1);
    expect(shims).toContain('The frame clock.');
});

/** What both hosts must agree on: everything but the busy flag of a moment. */
function seen(state: UiState) {
    return {
        page: state.page,
        user: state.user,
        zone: state.zone,
        actions: state.actions.map(({ id, label, kind, enabled, reason, on, href, visible }) => ({
            id,
            label,
            kind,
            enabled,
            reason,
            on,
            href,
            visible,
        })),
        fields: state.fields.map(({ id, label, type, required, value, error, editable, visible }) => ({
            id,
            label,
            type,
            required,
            value,
            error,
            editable,
            visible,
        })),
        messages: state.messages,
        dialogs: state.dialogs,
    };
}

test('without a browser the state of every page a click reaches is the browser state', async () => {
    test.setTimeout(180_000);
    const device: Device = test.info().project.name === 'phone' ? 'phone' : 'desktop';
    const headless = new HeadlessDriver();
    const browser = new Driver();
    try {
        // Which pages: those a fresh account reaches by clicks, found by the headless walk itself.
        const { visits } = await walk(headless, 'staff');
        expect(visits.length).toBeGreaterThan(5);
        const [h, b] = await Promise.all([headless.open('staff', device), browser.open('staff', device)]);
        const differ: string[] = [];
        for (const visit of visits) {
            const url = visit.state.page.url;
            // The browser before and after the headless host: other specs change shared data meanwhile,
            // so the headless state has to equal one of the two browser states around it.
            const first = seen(await browser.navigate(b.actor, url));
            const own = seen(await headless.navigate(h.actor, url));
            const second = seen(await browser.navigate(b.actor, url));
            const same = (x: unknown) => JSON.stringify(x) === JSON.stringify(own);
            if (!same(first) && !same(second)) {
                expect.soft(own, `${url} without a browser`).toEqual(second);
                differ.push(url);
            }
        }
        expect(differ).toEqual([]);
        expect(headless.problems(h.actor)).toEqual([]);
    } finally {
        await Promise.all([headless.shutdown(), browser.shutdown()]);
    }
});

test('the headless client is test tooling only: built outside public/, ignored by git, never in the image', () => {
    const config = readFileSync(new URL('../headless/vite.config.ts', import.meta.url), 'utf8');
    expect(config).toContain("outDir: fileURLToPath(new URL('../.headless', import.meta.url))");
    expect(readFileSync(new URL('../../.gitignore', import.meta.url), 'utf8').split('\n')).toContain('/e2e/.headless/');
    // The image takes the client only from public/ of its client stage.
    const dockerfile = readFileSync(new URL('../../Dockerfile', import.meta.url), 'utf8');
    expect(dockerfile).not.toMatch(/headless/);
    expect(dockerfile).toContain('COPY --from=client /src/public /app/public');
});
