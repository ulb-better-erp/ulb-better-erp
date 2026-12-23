import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

// Found in #336: Tailwind scanned the whole repository, so a `"lowercase"` in a Rust crate became a
// class and pushed the CSS over its budget (DS-PERF-01); 350 bytes of such classes were in the build.
// Classes may come only from the web client and the page frame.
const css = readFileSync(join(__dirname, '..', '..', 'css', 'app.css'), 'utf8');

describe('Tailwind sources', () => {
    it('turns off scanning the repository', () => {
        expect(css).toMatch(/@import 'tailwindcss' source\(none\);/);
    });

    it('scans only folders of the web client', () => {
        const sources = [...css.matchAll(/@source\s+(not\s+)?'([^']+)'/g)]
            .filter((match) => match[1] === undefined)
            .map((match) => match[2]);
        expect(sources.length).toBeGreaterThan(0);
        expect(sources.filter((path) => !['../js', '../views'].includes(path))).toEqual([]);
    });

    // Found in #1109: the examples of a design rule test (`overflow-scroll`) became classes and pushed
    // the CSS over its budget. Tests name classes only as examples, so they are never scanned.
    it('leaves the tests of the web client out', () => {
        const left = [...css.matchAll(/@source\s+not\s+'([^']+)'/g)].map((match) => match[1]);
        expect(left).toEqual(['../js/**/*.test.{ts,tsx}']);
    });
});
