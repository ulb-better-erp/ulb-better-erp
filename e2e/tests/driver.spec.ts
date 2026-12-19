import { Client, InMemoryTransport } from '@modelcontextprotocol/client';
import { InMemoryTransport as ServerSide } from '@modelcontextprotocol/server';

import { Driver } from '../driver/actors';
import { TOOLS, createDriverServer } from '../driver/server';
import { checkBaseUrl, resolvePath } from '../driver/target';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #190 (AIC-03, AIC-04): Claude drives the web client through the
// MCP driver; the tools never take selectors or scripts and refuse to leave the app.

test.describe.configure({ mode: 'serial' });

test('the driver accepts only loopback apps and only paths of the app', () => {
    const base = checkBaseUrl('http://127.0.0.1:8000/whatever');
    expect(base.href).toBe('http://127.0.0.1:8000/');
    expect(() => checkBaseUrl('https://erp.example.org')).toThrow(/loopback/);
    expect(() => checkBaseUrl('file:///etc/passwd')).toThrow(/http or https/);
    expect(resolvePath(base, '/search?q=Antrag')).toBe('http://127.0.0.1:8000/search?q=Antrag');
    for (const bad of [
        'https://evil.example',
        '//evil.example/x',
        'javascript:alert(1)',
        'search',
        '/\\evil.example',
    ]) {
        expect(() => resolvePath(base, bad), bad).toThrow();
    }
});

async function connect(driver: Driver) {
    const [client, server] = InMemoryTransport.createLinkedPair();
    await createDriverServer(driver).connect(server as unknown as ServerSide);
    const mcp = new Client({ name: 'driver-test', version: '0' });
    await mcp.connect(client);
    return mcp;
}

type Structured = Record<string, unknown> & {
    actor?: string;
    ok?: boolean;
    refused?: string;
    state?: { page: { component: string }; user: string | null; actions: { id: string; enabled: boolean }[] };
    page?: { component: string };
    actions?: { id: string; visible: boolean }[];
};

test('Claude signs in, reads the state, presses and sees the result over MCP @GRD-14.2:be0e', async ({
    baseURL,
}, testInfo) => {
    test.skip(testInfo.project.name !== 'desktop', 'one browser of its own per run is enough');
    const driver = new Driver(baseURL, `test-${testInfo.testId}`);
    const mcp = await connect(driver);
    try {
        const listed = await mcp.listTools();
        expect(listed.tools.map((tool) => tool.name)).toEqual([...TOOLS]);
        for (const tool of listed.tools) expect(tool.annotations?.readOnlyHint, tool.name).toBeDefined();

        const call = async (name: string, args: Record<string, unknown>) => {
            const response = await mcp.callTool({ name, arguments: args });
            return response as {
                isError?: boolean;
                content: { type: string; text?: string }[];
                structuredContent?: Structured;
            };
        };

        const opened = await call('actor_open', { persona: 'staff', device: 'desktop' });
        expect(opened.isError).toBeFalsy();
        const actor = opened.structuredContent!.actor!;
        expect(opened.content[0]!.text).toMatch(/^<untrusted_app_content>/);
        expect(opened.content[0]!.text).not.toMatch(/password/i);

        const state = (await call('ui_state', { actor })).structuredContent!;
        expect(state.page!.component).toBe('Home');
        expect(state.actions!.map((action) => action.id)).toContain('shell.nav:assigned');

        const pressed = (await call('ui_press', { actor, action: 'shell.nav:assigned' })).structuredContent!;
        expect(pressed.ok).toBe(true);
        expect(pressed.state!.page.component).toBe('Assigned');

        const refused = (await call('ui_press', { actor, action: 'shell.nowhere' })).structuredContent!;
        expect(refused).toMatchObject({ ok: false, refused: 'unknown' });

        const away = await call('ui_navigate', { actor, path: 'https://evil.example/' });
        expect(away.isError).toBe(true);

        const shot = await call('screenshot', { actor });
        expect(shot.content[0]!.type).toBe('image');

        expect((await call('console_errors', { actor })).structuredContent!.problems).toEqual([]);
        expect((await call('ui_state', { actor: 'actor-99' })).isError).toBe(true);
    } finally {
        await mcp.close();
        await driver.shutdown();
    }
});
