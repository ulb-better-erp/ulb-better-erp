import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { type Account, createAccount } from './accounts.ts';
import type { AxeViolation, Persona, ServerTiming, UiDriver, Vitals } from './actors.ts';
import type { Outcome, UiState } from './bridge.ts';
import { RUNNABLE_PERSONAS, Scenario, type Step, needsAccount, substitute } from './scenario.ts';

// The scenario runner (issue #191): every run gets its own browser context and, where needed, its
// own fresh account, so parallel runs share no state and give the same verdicts as serial ones.

const here = dirname(fileURLToPath(import.meta.url));
export const SCENARIOS = resolve(here, '../scenarios');

export interface Snapshot {
    page: string;
    url: string;
    actions: { id: string; enabled: boolean; visible: boolean; kind: string }[];
    messages: UiState['messages'];
    fieldErrors: number;
}

export interface StepResult {
    step: Step;
    ok: boolean;
    /** Why the step failed: a refusal of the bridge or an unmet expectation. */
    failure?: string;
    ms: number;
    after: Snapshot;
}

export interface RunResult {
    scenario: string;
    run: number;
    success: boolean;
    ms: number;
    /** The state right after the actor opened, before the first step. */
    start: Snapshot;
    steps: StepResult[];
    problems: string[];
    /** Worst lab values over the run. */
    vitals: Vitals;
    server: ServerTiming[];
    /** axe violations on the first visit of each page. */
    axe: (AxeViolation & { page: string })[];
}

function worst(a: number | null, b: number | null): number | null {
    return a === null ? b : b === null ? a : Math.max(a, b);
}

export function loadScenarios(filter = '', dir = SCENARIOS): Scenario[] {
    return readdirSync(dir)
        .filter((file) => file.endsWith('.json'))
        .sort()
        .map((file) => {
            const parsed = Scenario.safeParse(JSON.parse(readFileSync(join(dir, file), 'utf8')));
            if (!parsed.success) throw new Error(`e2e/scenarios/${file}: ${parsed.error.message}`);
            if (`${parsed.data.name}.json` !== file) throw new Error(`e2e/scenarios/${file}: name must match the file`);
            return parsed.data;
        })
        .filter((scenario) => scenario.name.includes(filter));
}

/** The scenarios the runner plays: pending ones wait for their features. */
export const runnable = (scenarios: Scenario[]) => scenarios.filter((scenario) => scenario.status === 'active');

function snapshot(state: UiState): Snapshot {
    return {
        page: state.page.component,
        url: state.page.url,
        actions: state.actions.map(({ id, enabled, visible, kind }) => ({ id, enabled, visible, kind })),
        messages: state.messages,
        fieldErrors: state.fields.filter((field) => field.error !== null).length,
    };
}

/** Why `state` does not meet `expected`, or `null` when it does. */
export function unmet(expected: Extract<Step, { expect: unknown }>['expect'], state: UiState): string | null {
    if (expected.page !== undefined && state.page.component !== expected.page) {
        return `page is ${state.page.component}, expected ${expected.page}`;
    }
    if (expected.zone !== undefined && state.zone !== expected.zone)
        return `zone is ${state.zone}, expected ${expected.zone}`;
    if (expected.signedIn !== undefined && (state.user !== null) !== expected.signedIn) {
        return expected.signedIn ? 'not signed in' : 'still signed in';
    }
    if (expected.action !== undefined) {
        const action = state.actions.find((entry) => entry.id === expected.action!.id);
        if (action === undefined) return `action ${expected.action.id} is not on the page`;
        if (expected.action.enabled !== undefined && action.enabled !== expected.action.enabled) {
            return `action ${action.id} is ${action.enabled ? 'enabled' : `disabled (${action.reason})`}`;
        }
        if (expected.action.on !== undefined && action.on !== expected.action.on)
            return `action ${action.id} is ${action.on ? 'on' : 'off'}`;
    }
    if (expected.message !== undefined) {
        const { kind, text } = expected.message;
        if (!state.messages.some((message) => message.kind === kind && message.text === text)) {
            return `no ${kind} message "${text}"`;
        }
    }
    return null;
}

/** Whether the runner can create `persona` now (narrows to the driver's `Persona`). */
function isRunnable(persona: string): persona is Persona {
    return (RUNNABLE_PERSONAS as readonly string[]).includes(persona);
}

export async function runScenario(driver: UiDriver, scenario: Scenario, run = 1): Promise<RunResult> {
    const started = performance.now();
    const persona = scenario.persona;
    if (scenario.status === 'pending' || !isRunnable(persona)) {
        throw new Error(`${scenario.name} is pending; the runner plays active scenarios only`);
    }
    const account: Account | undefined = needsAccount(scenario) ? createAccount('scenario') : undefined;
    const { actor, state: opened } = await driver.open(persona, scenario.device);
    const steps: StepResult[] = [];
    let success = true;
    let vitals: Vitals = { lcpMs: null, inpMs: null, cls: null };
    const axe: RunResult['axe'] = [];
    const audited = new Set<string>();
    const observe = async (state: UiState) => {
        const now = await driver.vitals(actor);
        vitals = {
            lcpMs: worst(vitals.lcpMs, now.lcpMs),
            inpMs: worst(vitals.inpMs, now.inpMs),
            cls: worst(vitals.cls, now.cls),
        };
        if (!audited.has(state.page.component)) {
            audited.add(state.page.component);
            for (const violation of await driver.axe(actor)) axe.push({ ...violation, page: state.page.component });
        }
    };
    // The driver's own sign-in is setup, not the task: its requests do not count.
    driver.serverTimes(actor);
    try {
        await observe(opened);
        for (const step of scenario.steps) {
            const t0 = performance.now();
            let state: UiState;
            let failure: string | undefined;
            if ('press' in step || 'fill' in step) {
                const outcome: Outcome =
                    'press' in step
                        ? await driver.press(actor, step.press)
                        : await driver.fill(actor, step.fill.field, substitute(step.fill.value, account));
                state = outcome.state;
                if (!outcome.ok) failure = `refused: ${outcome.refused}${outcome.reason ? ` (${outcome.reason})` : ''}`;
            } else if ('navigate' in step) {
                state = await driver.navigate(actor, step.navigate);
            } else {
                state = await driver.state(actor);
                failure = unmet(step.expect, state) ?? undefined;
            }
            // `step` keeps the scenario's placeholders: results never hold the run's account.
            const result: StepResult = {
                step,
                ok: failure === undefined,
                ms: performance.now() - t0,
                after: snapshot(state),
            };
            if (failure !== undefined) result.failure = failure;
            steps.push(result);
            await observe(state);
            if (failure !== undefined) {
                success = false;
                break;
            }
        }
        return {
            scenario: scenario.name,
            run,
            success,
            ms: performance.now() - started,
            start: snapshot(opened),
            steps,
            problems: driver.problems(actor),
            vitals,
            server: driver.serverTimes(actor),
            axe,
        };
    } finally {
        await driver.close(actor);
    }
}

/** Runs every scenario `repeat` times with at most `parallel` runs at once; results in a stable order. */
export async function runAll(driver: UiDriver, scenarios: Scenario[], parallel = 1, repeat = 1): Promise<RunResult[]> {
    const jobs = scenarios.flatMap((scenario) =>
        Array.from({ length: repeat }, (_, index) => ({ scenario, run: index + 1 })),
    );
    const results: RunResult[] = [];
    let next = 0;
    const worker = async () => {
        while (next < jobs.length) {
            const index = next++;
            const job = jobs[index]!;
            results[index] = await runScenario(driver, job.scenario, job.run);
        }
    };
    await Promise.all(Array.from({ length: Math.max(1, Math.min(parallel, jobs.length)) }, worker));
    return results;
}

export function writeResults(dir: string, results: RunResult[]): string {
    mkdirSync(dir, { recursive: true });
    const file = join(dir, 'result.json');
    writeFileSync(file, `${JSON.stringify(results, null, 2)}\n`);
    return file;
}
