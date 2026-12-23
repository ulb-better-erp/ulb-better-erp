import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

import { Driver } from '../driver/actors';
import { SCENARIOS, loadScenarios, runAll, runnable } from '../driver/run';
import { Scenario, fromJournal } from '../driver/scenario';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #191 (AIC-05): replayable scenarios, run in parallel.

test('every scenario file is valid and named after its file', () => {
    const files = readdirSync(SCENARIOS).filter((file) => file.endsWith('.json'));
    expect(files.length).toBeGreaterThan(0);
    expect(loadScenarios()).toHaveLength(files.length);
});

test('the schema refuses selectors, an unknown step and a scenario that does not end in its goal', () => {
    const base = { name: 'x', goal: 'g', requirements: ['UX-01'], persona: 'staff', optimalSteps: 1, pagesNeeded: 1 };
    expect(
        Scenario.safeParse({ ...base, steps: [{ press: 'shell.logout' }, { expect: { page: 'Home' } }] }).success,
    ).toBe(true);
    expect(Scenario.safeParse({ ...base, steps: [{ press: '#logout' }, { expect: {} }] }).success).toBe(false);
    expect(Scenario.safeParse({ ...base, steps: [{ click: 'shell.logout' }, { expect: {} }] }).success).toBe(false);
    expect(Scenario.safeParse({ ...base, steps: [{ press: 'shell.logout' }] }).success).toBe(false);
    expect(
        Scenario.safeParse({ ...base, optimalSteps: 3, steps: [{ press: 'shell.logout' }, { expect: {} }] }).success,
    ).toBe(false);
});

test.describe('runs', () => {
    test.describe.configure({ mode: 'serial', timeout: 120_000 });
    // Data a scenario's task needs that no fresh account brings: the OPAC model of bi-dashboard-builder.
    test.beforeAll(() => cli(['demo:seed', '--only', 'bi-platform']));

    test('parallel runs give the same verdicts as serial runs, and all succeed @UX-01.2:291c', async ({
        baseURL,
    }, testInfo) => {
        test.skip(testInfo.project.name !== 'desktop', 'the runner opens its own browser');
        const scenarios = runnable(loadScenarios());
        // The budget grows with the scenarios: every page gets its task scenario (#778), and a fixed
        // 120 s ran out once the set grew from 7 to 13 active scenarios (one serial and two parallel runs each).
        test.setTimeout(60_000 + scenarios.length * 10_000);
        const driver = new Driver(baseURL, `test-scenarios-${testInfo.testId}`);
        try {
            const serial = await runAll(driver, scenarios, 1, 1);
            const parallel = await runAll(driver, scenarios, 6, 2);
            const failures = [...serial, ...parallel]
                .filter((result) => !result.success)
                .map((result) => `${result.scenario} #${result.run}: ${result.steps.at(-1)?.failure}`);
            expect(failures).toEqual([]);
            const verdicts = (results: typeof serial) =>
                [...new Set(results.map((r) => `${r.scenario}:${r.success}`))].sort();
            expect(verdicts(parallel)).toEqual(verdicts(serial));
            expect(parallel).toHaveLength(scenarios.length * 2);
            // Parallel opens once launched a second browser that kept the runner alive after the run.
            expect(driver.launches).toBe(1);
            for (const result of parallel) expect(result.problems, result.scenario).toEqual([]);
        } finally {
            await driver.shutdown();
        }
    });

    test('a recorded driver journal replays to the same final page', async ({ baseURL }, testInfo) => {
        test.skip(testInfo.project.name !== 'desktop', 'the runner opens its own browser');
        const driver = new Driver(baseURL, `test-journal-${testInfo.testId}`);
        try {
            const { actor } = await driver.open('staff', 'desktop');
            await driver.fill(actor, 'shell.search', 'Antrag');
            await driver.press(actor, 'shell.search-submit');
            await driver.press(actor, 'shell.nav:assigned');
            await driver.close(actor);
            const scenario = fromJournal(readFileSync(driver.journal, 'utf8'), 'replayed', 'search, then assigned');
            expect(scenario.steps.at(-1)).toEqual({ expect: { page: 'Assigned' } });
            const [replay] = await runAll(driver, [scenario]);
            expect(replay!.success, replay!.steps.at(-1)?.failure).toBe(true);
        } finally {
            await driver.shutdown();
        }
    });
});

test('the scenario set covers the core systems and jumps between goals', () => {
    const scenarios = loadScenarios();
    const prefixes = new Set(scenarios.flatMap((scenario) => scenario.requirements.map((id) => id.split('-')[0])));
    for (const system of ['WI', 'TKT', 'KAP', 'CHT', 'ERP', 'AUT', 'BRD', 'UX'])
        expect([...prefixes], system).toContain(system);
    // Jumping between goals (owner 2026-12-09): several scenarios switch goals on the way.
    expect(scenarios.filter((scenario) => scenario.goals.length >= 2).length).toBeGreaterThanOrEqual(3);
});

test('scenario files hold no account data', () => {
    for (const file of readdirSync(SCENARIOS)) {
        expect(readFileSync(join(SCENARIOS, file), 'utf8'), file).not.toMatch(/@example\.test|[0-9a-f]{36}/);
    }
});
