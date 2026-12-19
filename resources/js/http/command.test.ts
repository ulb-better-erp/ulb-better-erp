import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

import { hasBody, requestInit, type Method } from './command';

const JS = join(__dirname, '..');

function sources(dir: string): string[] {
    return readdirSync(dir).flatMap((name) => {
        const path = join(dir, name);
        if (statSync(path).isDirectory()) return sources(path);
        return /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) ? [path] : [];
    });
}

/** Files that still call `fetch` themselves, each with its reason; the list only shrinks. */
const OWN_FETCH: Record<string, string> = {
    'references/badges.ts': 'a GET of badges, no body',
    'shell/chatApi.ts': 'reads and one write of the chat (#30), the write with a body; moves to http/command.ts',
    'tickets/api.ts': 'writes of the tickets base (#49) with a body each; moves to http/command.ts with #50',
};

describe('commands over REST', () => {
    it('sends a JSON body with every write, also without input (#52)', () => {
        for (const method of ['POST', 'PUT', 'PATCH'] as Method[]) {
            const init = requestInit(method, undefined, '');
            expect(init.body, method).toBe('{}');
            expect((init.headers as Record<string, string>)['content-type'], method).toBe('application/json');
            expect(requestInit(method, { a: 1 }, '').body, method).toBe('{"a":1}');
        }
        for (const method of ['GET', 'DELETE'] as Method[]) {
            expect(hasBody(method), method).toBe(false);
            expect(requestInit(method, undefined, '').body, method).toBeUndefined();
        }
    });

    it('sends the XSRF token on every call but a read', () => {
        const cookie = 'a=1; XSRF-TOKEN=abc%3D';
        const token = (method: Method) =>
            (requestInit(method, undefined, cookie).headers as Record<string, string>)['x-xsrf-token'];
        expect(token('GET')).toBeUndefined();
        for (const method of ['POST', 'PUT', 'PATCH', 'DELETE'] as Method[]) expect(token(method)).toBe('abc=');
    });

    it('fetch is called only by http/command.ts, so no call skips these rules', () => {
        const offenders = sources(JS)
            .map((path) => relative(JS, path).split('\\').join('/'))
            .filter((path) => !path.startsWith('http/') && !(path in OWN_FETCH))
            .filter((path) => /\bfetch\(/.test(readFileSync(join(JS, path), 'utf8')));
        expect(offenders).toEqual([]);
    });

    it('a call nobody awaits handles its failure, so a failed or aborted read never crashes the page', () => {
        // Found with #79: an aborted read on leaving the page rejected unhandled and ended the click-path walk.
        const offenders = sources(JS).flatMap((path) => {
            const text = readFileSync(path, 'utf8');
            return [...text.matchAll(/void command\(/g)].flatMap((match) => {
                const rest = text.slice(match.index);
                const end = rest.search(/\n\s*(return\b|\}, \[)/);
                const statement = end < 0 ? rest : rest.slice(0, end);
                return statement.includes('.catch(') ? [] : [relative(JS, path)];
            });
        });
        expect(offenders).toEqual([]);
    });

    it('lists only files that still call fetch', () => {
        const stale = Object.keys(OWN_FETCH).filter((path) => !/\bfetch\(/.test(readFileSync(join(JS, path), 'utf8')));
        expect(stale).toEqual([]);
    });
});
