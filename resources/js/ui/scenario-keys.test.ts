import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

import { uiKey } from './registry';

// A scenario names controls by their UI ID as text, so a key written as people read it (`bronze_tickets`) finds
// nothing: the control is registered as `bronze_5f_tickets`. Found in the review of #422; the scenario run in CI is
// slow to say so and names only the press.

const DIR = join(__dirname, '../../../e2e/scenarios');

/** Every UI ID with a key in a scenario: what it presses, fills and expects. */
function keyed(value: unknown): string[] {
    if (typeof value === 'string') return /^[a-z][a-zA-Z0-9-]*(\.[a-zA-Z0-9-]+)+:\S+$/.test(value) ? [value] : [];
    return value !== null && typeof value === 'object' ? Object.values(value).flatMap(keyed) : [];
}

const decoded = (key: string) =>
    key.replace(/_([0-9a-f]+)_/g, (_, code: string) => String.fromCodePoint(parseInt(code, 16)));

/** Whether `uiKey` gives this key for some text. */
const given = (id: string) => {
    const key = id.slice(id.indexOf(':') + 1);
    // `silver_a_x` would decode to a line feed: no name holds a control character.
    return uiKey(decoded(key)) === key && !/\p{Cc}/u.test(decoded(key));
};

describe('UI IDs in scenarios', () => {
    it.each(readdirSync(DIR).filter((file) => file.endsWith('.json')))('%s writes keys as uiKey does', (file) => {
        const steps = (JSON.parse(readFileSync(join(DIR, file), 'utf8')) as { steps: unknown }).steps;
        expect(keyed(steps).filter((id) => !given(id))).toEqual([]);
    });

    it('tells a raw key from an escaped one', () => {
        expect(given('bi.pipeline.node:bronze_tickets')).toBe(false);
        expect(given('bi.pipeline.node:silver_a_x')).toBe(false);
        expect(given('bi.pipeline.node:bronze_5f_tickets')).toBe(true);
        expect(given('shell.nav:okr_2f_roadmap')).toBe(true);
    });
});
