import { describe, expect, it } from 'vitest';

import {
    CHAT_APP_ENTRY,
    CHAT_APP_KEYS,
    budgetProblems,
    entryFiles,
    gzipBytes,
    type Manifest,
    ratchetProblems,
} from './web-size';

const manifest: Manifest = {
    'resources/js/app.tsx': { file: 'assets/app.js', isEntry: true, imports: ['_vendor.js'], css: ['assets/app.css'] },
    '_vendor.js': { file: 'assets/vendor.js', imports: ['_shared.js'] },
    '_shared.js': { file: 'assets/shared.js', imports: ['_vendor.js'], css: ['assets/shared.css', 'assets/app.css'] },
    'resources/js/pages/Home.tsx': { file: 'assets/Home.js', imports: ['_vendor.js'] },
};

describe('web size (DS-PERF-01)', () => {
    it('takes the entry, its static imports transitively and their CSS, not the pages', () => {
        expect(entryFiles(manifest)).toEqual({
            js: ['assets/app.js', 'assets/vendor.js', 'assets/shared.js'],
            css: ['assets/app.css', 'assets/shared.css'],
        });
        expect(() => entryFiles({})).toThrow(/no entry/);
        expect(() => entryFiles({ 'resources/js/app.tsx': { file: 'a.js', imports: ['_gone.js'] } })).toThrow(
            /no chunk _gone/,
        );
    });

    it('measures gzip deterministically', () => {
        expect(gzipBytes('a'.repeat(10_000))).toBe(gzipBytes('a'.repeat(10_000)));
        expect(gzipBytes('a'.repeat(10_000))).toBeLessThan(100);
    });

    it('fails over budget with both numbers and on a missing budget', () => {
        const budgets = { web_entry_js_gzip_bytes: 100, web_css_gzip_bytes: 50 };
        expect(budgetProblems({ js: 100, css: 50 }, budgets)).toEqual([]);
        expect(budgetProblems({ js: 101, css: 50 }, budgets)).toEqual([
            'DS-PERF-01: entry JavaScript is 101 bytes gzip, budget 100 (web_entry_js_gzip_bytes)',
        ]);
        expect(budgetProblems({ js: 1, css: 1 }, { web_entry_js_gzip_bytes: 0 })).toHaveLength(2);
    });

    it('refuses a raised budget against the base and accepts a lowered or new one', () => {
        const base = { web_entry_js_gzip_bytes: 100, web_css_gzip_bytes: 50 };
        expect(ratchetProblems({ web_entry_js_gzip_bytes: 101, web_css_gzip_bytes: 50 }, base)).toEqual([
            'DS-PERF-01: web_entry_js_gzip_bytes raised from 100 to 101; budgets only fall, loosening needs the owner',
        ]);
        expect(ratchetProblems({ web_entry_js_gzip_bytes: 90, web_css_gzip_bytes: 50 }, base)).toEqual([]);
        expect(ratchetProblems({ web_entry_js_gzip_bytes: 90, web_css_gzip_bytes: 50 }, {})).toEqual([]);
    });

    // req: CHT-11.5
    it('holds the chat app, its own entry, to its own JavaScript budget and the same CSS budget', () => {
        const chat: Manifest = {
            ...manifest,
            [CHAT_APP_ENTRY]: {
                file: 'assets/chat-app.js',
                isEntry: true,
                imports: ['_vendor.js'],
                css: ['assets/app.css'],
            },
            'resources/js/pages/chat-app/Show.tsx': { file: 'assets/ChatShow.js', imports: ['_vendor.js'] },
        };
        // The app does not carry the platform's pages, and the platform's entry does not carry the app.
        expect(entryFiles(chat, CHAT_APP_ENTRY).js).toEqual([
            'assets/chat-app.js',
            'assets/vendor.js',
            'assets/shared.js',
        ]);
        expect(entryFiles(chat).js).not.toContain('assets/chat-app.js');
        const budgets = { chat_app_entry_js_gzip_bytes: 100, web_css_gzip_bytes: 50 };
        expect(budgetProblems({ js: 100, css: 50 }, budgets, CHAT_APP_KEYS)).toEqual([]);
        expect(budgetProblems({ js: 101, css: 50 }, budgets, CHAT_APP_KEYS)).toEqual([
            'DS-PERF-01: entry JavaScript is 101 bytes gzip, budget 100 (chat_app_entry_js_gzip_bytes)',
        ]);
        expect(budgetProblems({ js: 1, css: 1 }, { web_css_gzip_bytes: 50 }, CHAT_APP_KEYS)).toEqual([
            'budgets.json: `chat_app_entry_js_gzip_bytes` must be a positive whole number',
        ]);
        expect(
            ratchetProblems({ chat_app_entry_js_gzip_bytes: 101 }, { chat_app_entry_js_gzip_bytes: 100 }),
        ).toHaveLength(1);
    });
});
