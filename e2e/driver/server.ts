import { McpServer } from '@modelcontextprotocol/server';
import { z } from 'zod';

import type { UiDriver } from './actors.ts';
import { compact } from './compact.ts';

// The MCP surface of the driver (issue #190, okf/ai-control/ui-bridge.md). Fixed tools in a fixed
// order; every text read from the app comes back inside `untrusted_app_content`.

const untrusted = (value: unknown) =>
    `<untrusted_app_content>\n${JSON.stringify(value, null, 2)}\n</untrusted_app_content>`;

function result(value: Record<string, unknown>) {
    return { content: [{ type: 'text' as const, text: untrusted(value) }], structuredContent: value };
}

function failure(error: unknown) {
    return {
        content: [{ type: 'text' as const, text: error instanceof Error ? error.message : String(error) }],
        isError: true,
    };
}

async function guarded<T>(run: () => Promise<T>, done: (value: T) => ReturnType<typeof result>) {
    try {
        return done(await run());
    } catch (error) {
        return failure(error);
    }
}

const actor = z.string().describe('Handle from actor_open, e.g. "actor-1".');

export const TOOLS = [
    'actor_open',
    'actor_close',
    'ui_state',
    'ui_press',
    'ui_fill',
    'ui_navigate',
    'screenshot',
    'console_errors',
] as const;

/** A host; only the browser host can take screenshots (okf/ai-control/headless.md). */
export type HostDriver = UiDriver & { screenshot?(id: string, fullPage: boolean): Promise<Buffer> };

export function createDriverServer(driver: HostDriver): McpServer {
    const server = new McpServer({ name: 'ulb-ai-driver', version: '0.1.0' });

    server.registerTool(
        'actor_open',
        {
            description:
                'Open a browser actor on the test environment. persona "staff" signs in a fresh staff account (no password is returned); "guest" stays on the sign-in page.',
            inputSchema: z.object({
                persona: z.enum(['guest', 'staff']),
                device: z.enum(['desktop', 'phone']).default('desktop'),
            }),
            annotations: { readOnlyHint: false, destructiveHint: true, openWorldHint: false },
        },
        ({ persona, device }) =>
            guarded(
                () => driver.open(persona, device),
                (opened) => result({ ...opened }),
            ),
    );

    server.registerTool(
        'actor_close',
        {
            description: 'Close an actor and its browser context.',
            inputSchema: z.object({ actor }),
            annotations: { readOnlyHint: false, destructiveHint: true, openWorldHint: false },
        },
        ({ actor }) =>
            guarded(
                () => driver.close(actor),
                () => result({ closed: actor }),
            ),
    );

    server.registerTool(
        'ui_state',
        {
            description:
                'Current state of the web client: page, user, busy flag, every action with enabled/disabled and the reason, fields with values and errors, messages, open dialogs. No HTML. format "compact": a few short lines instead of JSON (legend in okf/ai-control/headless.md).',
            inputSchema: z.object({ actor, format: z.enum(['json', 'compact']).default('json') }),
            annotations: { readOnlyHint: true, openWorldHint: false },
        },
        ({ actor, format }) =>
            guarded(
                () => driver.state(actor),
                (state) => (format === 'compact' ? result({ compact: compact(state) }) : result({ ...state })),
            ),
    );

    server.registerTool(
        'ui_press',
        {
            description:
                'Press an action by its ID (from ui_state). Refused without effect when it is unknown, disabled (with the reason) or not visible. Returns the state after the app is idle.',
            inputSchema: z.object({ actor, action: z.string() }),
            annotations: { readOnlyHint: false, destructiveHint: true, openWorldHint: false },
        },
        ({ actor, action }) =>
            guarded(
                () => driver.press(actor, action),
                (outcome) => result({ ...outcome }),
            ),
    );

    server.registerTool(
        'ui_fill',
        {
            description:
                'Set the value of a field by its ID (from ui_state). Refused when unknown, hidden or not editable.',
            inputSchema: z.object({ actor, field: z.string(), value: z.string().max(10_000) }),
            annotations: { readOnlyHint: false, destructiveHint: false, openWorldHint: false },
        },
        ({ actor, field, value }) =>
            guarded(
                () => driver.fill(actor, field, value),
                (outcome) => result({ ...outcome }),
            ),
    );

    server.registerTool(
        'ui_navigate',
        {
            description: 'Open a path of the app, e.g. "/assigned" or "/search?q=Antrag". Other origins are refused.',
            inputSchema: z.object({ actor, path: z.string().max(2_000) }),
            annotations: { readOnlyHint: false, destructiveHint: false, openWorldHint: false },
        },
        ({ actor, path }) =>
            guarded(
                () => driver.navigate(actor, path),
                (state) => result({ ...state }),
            ),
    );

    server.registerTool(
        'screenshot',
        {
            description: "PNG of the actor's page, for looking only; act through ui_press and ui_fill.",
            inputSchema: z.object({ actor, fullPage: z.boolean().default(false) }),
            annotations: { readOnlyHint: true, openWorldHint: false },
        },
        async ({ actor, fullPage }) => {
            try {
                if (driver.screenshot === undefined)
                    throw new Error('no screenshot without a browser: start the driver with the browser host');
                const png = await driver.screenshot(actor, fullPage);
                return { content: [{ type: 'image' as const, data: png.toString('base64'), mimeType: 'image/png' }] };
            } catch (error) {
                return failure(error);
            }
        },
    );

    server.registerTool(
        'console_errors',
        {
            description: 'Console errors, page errors, failed requests and HTTP 5xx of the actor since the last call.',
            inputSchema: z.object({ actor }),
            annotations: { readOnlyHint: true, openWorldHint: false },
        },
        ({ actor }) =>
            guarded(
                () => Promise.resolve(driver.problems(actor)),
                (problems) => result({ problems }),
            ),
    );

    return server;
}
