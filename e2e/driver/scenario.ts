import { z } from 'zod';

// Scenarios: replayable flows on the UI bridge (issue #191, okf/ai-control/scenarios.md).
// JSON files in e2e/scenarios/; only action and field IDs, never selectors.

const id = z
    .string()
    .regex(/^[a-z][a-z0-9-]*(\.[a-z][a-zA-Z0-9-]*)+(:[A-Za-z0-9._-]+)?(~\d+)?$/, 'a UI ID like area.name');

export const Step = z.union([
    z.object({ press: id }).strict(),
    z.object({ fill: z.object({ field: id, value: z.string() }).strict() }).strict(),
    z.object({ navigate: z.string().startsWith('/') }).strict(),
    z
        .object({
            expect: z
                .object({
                    page: z.string().optional(),
                    zone: z.enum(['n', 'v3']).optional(),
                    signedIn: z.boolean().optional(),
                    action: z
                        .object({ id, enabled: z.boolean().optional(), on: z.boolean().optional() })
                        .strict()
                        .optional(),
                    message: z
                        .object({ kind: z.enum(['status', 'alert']), text: z.string() })
                        .strict()
                        .optional(),
                })
                .strict(),
        })
        .strict(),
]);
export type Step = z.infer<typeof Step>;

/** Personas the runner can create now (org-admin: `roles:bootstrap`); the others need seeded roles and are only allowed while pending. */
export const RUNNABLE_PERSONAS = ['guest', 'staff', 'org-admin'] as const;

export const Scenario = z
    .object({
        $schema: z.string().optional(),
        name: z.string().regex(/^[a-z][a-z0-9-]*$/),
        goal: z.string().min(1),
        /** Further goals the person jumps to on the way (UX-05: quickly fetch other information). */
        goals: z.array(z.string().min(1)).default([]),
        /** OKF requirement IDs the scenario exercises. */
        requirements: z.array(z.string().regex(/^[A-Z]{2,4}-\d{2}$/)).min(1),
        /** `pending` until the features exist: validated, not run; `pendingOn` names the issues. */
        status: z.enum(['active', 'pending']).default('active'),
        pendingOn: z.array(z.number().int().positive()).default([]),
        persona: z.enum([
            ...RUNNABLE_PERSONAS,
            'service-agent',
            'department-head',
            'hr-officer',
            'flow-admin',
        ]),
        zone: z.enum(['n', 'v3']).default('n'),
        device: z.enum(['desktop', 'phone']).default('desktop'),
        /** Steps a person needs at least (press, fill, navigate); the basis of step efficiency. */
        optimalSteps: z.number().int().positive(),
        /** Distinct pages the task needs at least (R of lostness, okf/ai-control/ux-metrics.md). */
        pagesNeeded: z.number().int().positive(),
        steps: z.array(Step).min(1),
    })
    .strict()
    .superRefine((scenario, ctx) => {
        const acts = scenario.steps.filter((step) => !('expect' in step)).length;
        if (acts < scenario.optimalSteps) {
            ctx.addIssue({
                code: 'custom',
                message: `optimalSteps ${scenario.optimalSteps} > ${acts} steps in the file`,
            });
        }
        if (scenario.status === 'pending' && scenario.pendingOn.length === 0) {
            ctx.addIssue({ code: 'custom', message: 'a pending scenario names the issues it waits for (pendingOn)' });
        }
        if (scenario.status === 'active' && scenario.pendingOn.length > 0) {
            ctx.addIssue({ code: 'custom', message: 'an active scenario waits for nothing; drop pendingOn' });
        }
        if (scenario.status === 'active' && !(RUNNABLE_PERSONAS as readonly string[]).includes(scenario.persona)) {
            ctx.addIssue({
                code: 'custom',
                message: `persona ${scenario.persona} needs seeded roles; keep the scenario pending`,
            });
        }
        if (!('expect' in scenario.steps.at(-1)!)) {
            ctx.addIssue({ code: 'custom', message: 'the last step must be an expect: the goal state of the task' });
        }
    });
export type Scenario = z.infer<typeof Scenario>;

/** `{{email}}` and `{{password}}` stand for the run's own fresh account (guest scenarios that sign in). */
export function substitute(value: string, account: { email: string; password: string } | undefined): string {
    return value.replace(/\{\{(email|password)\}\}/g, (match, key: 'email' | 'password') => {
        if (account === undefined)
            throw new Error(`${match} needs an account; the runner creates one when a step uses it`);
        return account[key];
    });
}

export function needsAccount(scenario: Scenario): boolean {
    return scenario.steps.some((step) => 'fill' in step && /\{\{(email|password)\}\}/.test(step.fill.value));
}

/** A driver journal (runs/<run>/journal.jsonl) as a scenario: one explored flow becomes replayable. */
export function fromJournal(jsonl: string, name: string, goal: string): Scenario {
    const lines = jsonl
        .split('\n')
        .filter((line) => line.trim() !== '')
        .map(
            (line) =>
                JSON.parse(line) as {
                    tool: string;
                    args: Record<string, string>;
                    outcome: { ok: boolean; page?: string };
                },
        );
    const open = lines.find((line) => line.tool === 'actor_open');
    if (open === undefined) throw new Error('the journal has no actor_open');
    const steps: Step[] = [];
    const pages = new Set<string>();
    for (const line of lines) {
        if (line.outcome.page) pages.add(line.outcome.page);
        if (!line.outcome.ok) continue;
        if (line.tool === 'ui_press') steps.push({ press: line.args.action! });
        if (line.tool === 'ui_fill') {
            // The run's own account replaces the recorded one: its address and password are new each run.
            const value =
                line.args.value === '<redacted>'
                    ? '{{password}}'
                    : line.args.field === 'login.email'
                      ? '{{email}}'
                      : line.args.value!;
            steps.push({ fill: { field: line.args.field!, value } });
        }
        if (line.tool === 'ui_navigate') steps.push({ navigate: line.args.path! });
    }
    const last = [...lines].reverse().find((line) => line.outcome.page);
    steps.push({ expect: { page: last?.outcome.page ?? '' } });
    return Scenario.parse({
        name,
        goal,
        requirements: ['AIC-05'],
        persona: open.args.persona,
        device: open.args.device,
        optimalSteps: Math.max(1, steps.length - 1),
        pagesNeeded: Math.max(1, pages.size),
        steps,
    });
}
