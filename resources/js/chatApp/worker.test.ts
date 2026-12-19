import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { describe, expect, it } from 'vitest';

// The service worker is a plain file in public/ (it needs the app's scope, so it is served as it is).
// It runs here against a fake worker scope: what it caches and what it leaves alone.
const source = readFileSync('public/chat-app/sw.js', 'utf8');

type Listener = (event: Record<string, unknown>) => void;

function worker(origin = 'https://erp.example') {
    const listeners: Record<string, Listener> = {};
    const stored = new Map<string, Response>();
    const cache = {
        add: async (url: string) => void stored.set(url, new Response('offline')),
        match: async (request: Request | string) => stored.get(typeof request === 'string' ? request : request.url),
        put: async (request: Request, response: Response) => void stored.set(request.url, response),
    };
    const caches = {
        open: async () => cache,
        match: async (url: string) => stored.get(url),
        keys: async () => ['chat-app-code-v1', 'old'],
        delete: async () => true,
    };
    let fetched: string[] = [];
    let online = true;
    const self = {
        location: { origin },
        addEventListener: (name: string, listener: Listener) => void (listeners[name] = listener),
        skipWaiting: () => undefined,
        clients: { claim: async () => undefined },
    };
    const fetcher = async (request: Request) => {
        fetched.push(request.url);
        if (!online) throw new Error('offline');
        return new Response('code');
    };
    runInNewContext(source, { self, caches, fetch: fetcher, URL });
    const respond = (request: Request): Promise<Response> | undefined => {
        let answer: Promise<Response> | undefined;
        listeners.fetch({ request, respondWith: (promise: Promise<Response>) => void (answer = promise) });
        return answer;
    };
    return {
        stored,
        respond,
        install: async () => {
            let wait: Promise<unknown> = Promise.resolve();
            listeners.install({ waitUntil: (promise: Promise<unknown>) => void (wait = promise) });
            await wait;
        },
        fetched: () => fetched,
        reset: () => (fetched = []),
        offline: () => void (online = false),
    };
}

function request(url: string, init: { mode?: RequestMode; method?: string } = {}): Request {
    const made = new Request(url, { method: init.method ?? 'GET' });
    if (init.mode === 'navigate') Object.defineProperty(made, 'mode', { value: 'navigate' });
    return made;
}

describe('chat app service worker (CHT-11 decision: caches code only)', () => {
    // req: CHT-11.1
    it('caches built code and the offline page, and nothing of a conversation', async () => {
        const w = worker();
        await w.install();
        expect([...w.stored.keys()]).toEqual(['/chat-app/offline.html']);

        const code = request('https://erp.example/build/assets/app-abc.js');
        expect(await w.respond(code)!.then((r) => r.text())).toBe('code');
        expect(w.stored.has(code.url)).toBe(true);

        // Messages, the commands' API, the page itself and other origins are left to the network.
        for (const url of [
            'https://erp.example/api/spaces/1/chat',
            'https://erp.example/chat-app',
            'https://erp.example/spaces/1',
            'https://erp.example/build/manifest.json',
            'https://other.example/build/assets/app-abc.js',
        ])
            expect(w.respond(request(url)), url).toBeUndefined();
        expect(w.respond(request('https://erp.example/build/assets/x.js', { method: 'POST' }))).toBeUndefined();
        // Only the one code file was stored besides the offline page.
        expect(w.stored.size).toBe(2);
    });

    // req: CHT-11.1
    it('never stores a page it fetched, only code', async () => {
        const w = worker();
        await w.install();
        await w.respond(request('https://erp.example/chat-app/start', { mode: 'navigate' }));
        expect([...w.stored.keys()]).toEqual(['/chat-app/offline.html']);
    });

    // req: CHT-11.1
    it('answers a page load offline with the offline page, and serves code again from its cache', async () => {
        const w = worker();
        await w.install();
        const code = request('https://erp.example/build/assets/app-abc.js');
        await w.respond(code);
        w.offline();
        const page = w.respond(request('https://erp.example/chat-app', { mode: 'navigate' }));
        expect(await page!.then((r) => r.text())).toBe('offline');
        w.reset();
        expect(await w.respond(code)!.then((r) => r.text())).toBe('code');
        expect(w.fetched()).toEqual([]);
    });
});
