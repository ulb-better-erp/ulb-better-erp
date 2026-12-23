// The one way the web client calls a registry command over REST (okf/architecture/registry.md). The REST
// door reads the input of POST, PUT and PATCH from a JSON body and refuses a write without one (415), so
// this helper always sends one; GET and DELETE carry their input in the path or query. Found in #52: a
// POST without a body. `fetch` outside `resources/js/http/` is refused by `command.test.ts`.

export type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/** The session's XSRF token from its cookie, sent back as header on writes. */
export function xsrfToken(cookie: string): string | null {
    const found = cookie
        .split(';')
        .map((part) => part.trim())
        .find((part) => part.startsWith('XSRF-TOKEN='));
    return found ? decodeURIComponent(found.slice('XSRF-TOKEN='.length)) : null;
}

/** A refused call with the server's message. */
export class CommandError extends Error {
    constructor(
        readonly status: number,
        message: string,
    ) {
        super(message);
    }
}

/** The message of a refused call: the server's text, else the status. */
export function messageOf(status: number, body: unknown): string {
    const message = (body ?? {}) as { message?: unknown };
    return typeof message.message === 'string' && message.message !== '' ? message.message : `HTTP ${status}`;
}

/** Whether the REST door reads this method's input from a JSON body. */
export function hasBody(method: Method): boolean {
    return method === 'POST' || method === 'PUT' || method === 'PATCH';
}

/** The request for `method`: a JSON body (`{}` when none is given) exactly for the methods that need one. */
export function requestInit(method: Method, body: object | undefined, cookie: string): RequestInit {
    const headers: Record<string, string> = { accept: 'application/json' };
    const init: RequestInit = { method, headers, credentials: 'same-origin' };
    if (hasBody(method)) {
        headers['content-type'] = 'application/json';
        init.body = JSON.stringify(body ?? {});
    }
    const token = xsrfToken(cookie);
    if (token !== null && method !== 'GET') headers['x-xsrf-token'] = token;
    return init;
}

/**
 * Announces every call as `start` and, answered or failed, `finish`: the test bridge (ui/bridge.ts) counts them
 * like page visits, so a driver waits for a save that then opens the next page (#414: a press returned before it).
 */
export const commands = new EventTarget();

/** Calls a command; resolves with the answer, rejects with a `CommandError`. */
export async function command(method: Method, path: string, body?: object): Promise<unknown> {
    commands.dispatchEvent(new Event('start'));
    try {
        const response = await fetch(path, requestInit(method, body, document.cookie));
        const answer: unknown = await response.json().catch(() => null);
        if (!response.ok) throw new CommandError(response.status, messageOf(response.status, answer));
        return answer;
    } finally {
        commands.dispatchEvent(new Event('finish'));
    }
}
