import { readFileSync } from 'node:fs';

import { type Budgets, isDeadEnd, klmSeconds, loosened, lostness, percentile, scenarioReport } from '../driver/metrics';
import type { RunResult, Snapshot } from '../driver/run';
import { Scenario } from '../driver/scenario';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #192 (AIC-06): every metric on fixed input, formulas from
// okf/ai-control/ux-metrics.md.

const budgets = JSON.parse(readFileSync(new URL('../ux-budgets.json', import.meta.url), 'utf8')) as Budgets;

test('lostness follows Smith (1996)', () => {
    expect(lostness(['A', 'B', 'C'], 3)).toBe(0);
    // One revisit: S = 4, N = 3, R = 3 -> sqrt((3/4 - 1)^2) = 0.25
    expect(lostness(['A', 'B', 'A', 'C'], 3)).toBe(0.25);
    // Staying on a page is one visit, not several.
    expect(lostness(['A', 'A', 'B'], 2)).toBe(0);
    // Wandering: S = 6, N = 4, R = 2 -> sqrt((4/6 - 1)^2 + (2/4 - 1)^2) = 0.601
    expect(lostness(['A', 'B', 'C', 'B', 'D', 'A'], 2)).toBe(0.601);
});

test('KLM adds mental, pointing and click time per act and keystrokes per character', () => {
    expect(klmSeconds([{ press: 'a.b' }, { expect: {} }])).toBe(2.65);
    // 2.65 + 2 * 0.4 (hands) + 6 * 0.28 = 5.13
    expect(klmSeconds([{ fill: { field: 'a.b', value: 'Antrag' } }])).toBe(5.13);
});

const snap = (actions: Snapshot['actions'], messages: Snapshot['messages'] = []): Snapshot => ({
    page: 'Home',
    url: '/',
    actions,
    messages,
    fieldErrors: 0,
});

test('a dead end has no enabled visible action and no message', () => {
    expect(isDeadEnd(snap([]))).toBe(true);
    expect(isDeadEnd(snap([{ id: 'a.b', enabled: false, visible: true, kind: 'button' }]))).toBe(true);
    expect(isDeadEnd(snap([{ id: 'a.b', enabled: true, visible: false, kind: 'button' }]))).toBe(true);
    expect(isDeadEnd(snap([], [{ kind: 'status', text: 'Gespeichert.' }]))).toBe(false);
    expect(isDeadEnd(snap([{ id: 'a.b', enabled: true, visible: true, kind: 'link' }]))).toBe(false);
});

test('percentile is nearest-rank', () => {
    expect(percentile([], 75)).toBeNull();
    expect(percentile([5, 1, 3, 2], 75)).toBe(3);
    expect(percentile([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 95)).toBe(10);
});

// req: UX-01.2
test('the report breaks budgets, ignores unmeasured values and slow-on-purpose requests', () => {
    const scenario = Scenario.parse({
        name: 'x',
        goal: 'g',
        requirements: ['UX-01'],
        persona: 'staff',
        optimalSteps: 1,
        pagesNeeded: 2,
        steps: [{ press: 'shell.nav:assigned' }, { expect: { page: 'Assigned' } }],
    });
    const nav = [{ id: 'shell.nav:home', enabled: true, visible: true, kind: 'link' }];
    const run = (over: Partial<RunResult>): RunResult => ({
        scenario: 'x',
        run: 1,
        success: true,
        ms: 1000,
        start: snap(nav),
        steps: [
            { step: { press: 'shell.nav:assigned' }, ok: true, ms: 10, after: { ...snap(nav), page: 'Assigned' } },
            { step: { expect: { page: 'Assigned' } }, ok: true, ms: 1, after: { ...snap(nav), page: 'Assigned' } },
        ],
        problems: [],
        vitals: { lcpMs: null, inpMs: 120, cls: 0 },
        server: [
            { request: 'GET /assigned', ms: 20 },
            { request: 'POST /login', ms: 900 },
        ],
        axe: [],
        ...over,
    });
    const good = scenarioReport(scenario, [run({})], budgets);
    expect(good.breaches).toEqual([]);
    expect(good.lcpMs).toBeNull();
    expect(good.serverP95Ms).toBe(20);
    expect(good.stepEfficiency).toBe(1);

    const bad = scenarioReport(
        scenario,
        [
            run({
                vitals: { lcpMs: 3000, inpMs: 450, cls: 0.3 },
                axe: [{ id: 'color-contrast', impact: 'serious', nodes: 2, page: 'Assigned' }],
            }),
            run({ success: false, problems: ['console: boom'] }),
        ],
        budgets,
    );
    expect(bad.breaches.map((breach) => breach.split(' ')[0])).toEqual([
        'taskSuccess',
        'problems',
        'lcpMs',
        'inpMs',
        'cls',
        'axeSeriousOrCritical',
    ]);
});

test('budgets only tighten', () => {
    expect(loosened(budgets, { ...budgets, inpMs: 150, taskSuccess: 1 })).toEqual([]);
    expect(loosened(budgets, { ...budgets, inpMs: 250, stepEfficiency: 0.5 })).toEqual([
        'stepEfficiency: 1 -> 0.5',
        'inpMs: 200 -> 250',
    ]);
    expect(loosened(budgets, { ...budgets, slowOnPurpose: { ...budgets.slowOnPurpose, 'GET /': 'x' } })).toEqual([
        'slowOnPurpose: new exception GET /',
    ]);
});
