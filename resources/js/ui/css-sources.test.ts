import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

/**
 * DS-PERF-01: Tailwind builds the CSS from the classes it finds in the scanned files. Test files
 * name classes only as examples (the design rules), so they stay out of the scan: a rule test that
 * listed `overflow-scroll` once grew the CSS past its budget (#1109).
 */
const css = readFileSync(join(__dirname, '../../css/app.css'), 'utf8');

describe('CSS sources', () => {
    it('DS-PERF-01 scans the web client but not its tests', () => {
        expect(css).toMatch(/^@source '\.\.\/js';$/m);
        expect(css).toMatch(/^@source not '\.\.\/js\/\*\*\/\*\.test\.\{ts,tsx\}';$/m);
    });
});
