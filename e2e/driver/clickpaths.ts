import { readdirSync, readFileSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

import type { Account } from './accounts.ts';
import { Driver, type Persona, type UiDriver } from './actors.ts';
import type { UiState } from './bridge.ts';
import { HeadlessDriver } from './headless.ts';
import { isDeadEnd } from './metrics.ts';
import { loadScenarios } from './run.ts';
import type { Scenario } from './scenario.ts';

// Click paths (okf/ai-control/headless.md, okf/ai-control/ux-standards.md): a breadth-first walk over
// the links a person can click, from the start page of each persona. Only links are pressed (a GET
// visit, no change of data); buttons are never pressed. The walk gives the shortest click path to
// every page and checks every state it saw against rules of ISO 9241-110 and ISO/IEC 25010:2023.
// The evaluation is pure and unit-tested in tests/clickpaths.spec.ts.

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = resolve(here, '../../resources/js/pages');
export const BUDGETS = resolve(here, '../clickpath-budgets.json');

/** One state the walk reached: by which presses from the persona's start page. */
export interface Visit {
    persona: string;
    key: string;
    depth: number;
    path: string[];
    state: UiState;
}

/** A link press that did not lead to a working page. */
export interface Broken {
    persona: string;
    from: string;
    action: string;
    why: string;
}

export interface Walk {
    visits: Visit[];
    broken: Broken[];
    problems: string[];
    /** Controls that changed their label or target on the way to another page (`relabelled`). */
    relabels: string[];
}

/** A URL as a node: numeric path segments are one template, so `/work-items/12` and `/13` are one page. */
export function nodeKey(url: string): string {
    const parsed = new URL(url, 'http://app.invalid');
    const path = parsed.pathname.replace(/\/\d+(?=\/|$)/g, '/{n}');
    return parsed.search === '' ? path : `${path}?${[...parsed.searchParams.keys()].sort().join('&')}`;
}

/** The links of a state the walk follows: visible, enabled, inside the app, one per target. */
export function followable(state: UiState): { id: string; href: string }[] {
    const targets = new Set<string>();
    const links: { id: string; href: string }[] = [];
    for (const action of state.actions) {
        if (action.kind !== 'link' || !action.enabled || !action.visible || action.href === undefined) continue;
        if (!action.href.startsWith('/') || action.href.startsWith('//')) continue;
        const target = nodeKey(action.href);
        if (targets.has(target)) continue;
        targets.add(target);
        links.push({ id: action.id, href: action.href });
    }
    return links;
}

/**
 * What a screen offers, without the data in it: its component and its action IDs without list keys.
 * Two catalog entries with the same controls are one screen; the walk explores each screen once.
 */
export function signature(state: UiState): string {
    const ids = new Set(state.actions.map((action) => action.id.replace(/~\d+$/, '').split(':')[0]!));
    return `${state.page.component} ${[...ids].sort().join(' ')}`;
}

/**
 * Controls on both sides of a press that leads to another page keep their label and target (ISO 9241-110
 * conformity with user expectations): the shell does not change its words because a person moved on.
 * The pressed control may change (a badge "new" goes once its page was seen).
 */
export function relabelled(before: UiState, after: UiState, pressed: string): string[] {
    if (before.page.component === after.page.component) return [];
    const next = new Map(after.actions.map((action) => [action.id, action]));
    return before.actions.flatMap((action) => {
        const other = next.get(action.id);
        if (other === undefined || action.id === pressed) return [];
        if (other.label === action.label && other.href === action.href) return [];
        return [
            `${action.id}: ${JSON.stringify(action.label)} ${action.href ?? ''} -> ${JSON.stringify(other.label)} ${other.href ?? ''} (${before.page.component} -> ${after.page.component})`,
        ];
    });
}

export async function walk(driver: UiDriver, who: string, account?: Account, maxPresses = 400): Promise<Walk> {
    const persona: Persona = who === 'guest' ? 'guest' : 'staff';
    const { actor, state: start } = await driver.open(persona, 'desktop', account);
    const visits: Visit[] = [];
    const broken: Broken[] = [];
    const problems: string[] = [];
    const relabels: string[] = [];
    const seen = new Set<string>([nodeKey(start.page.url)]);
    const explored = new Set<string>([signature(start)]);
    const queue: Visit[] = [{ persona: who, key: nodeKey(start.page.url), depth: 0, path: [], state: start }];
    visits.push(queue[0]!);
    let presses = 0;
    let cut = false;
    try {
        while (queue.length > 0 && presses < maxPresses) {
            const visit = queue.shift()!;
            for (const link of followable(visit.state)) {
                if (seen.has(nodeKey(link.href))) continue;
                if (presses >= maxPresses) {
                    cut = true;
                    continue;
                }
                seen.add(nodeKey(link.href));
                // Back on the page of the visit, then a real press of the link (not a jump to its href).
                const here = await driver.navigate(actor, visit.state.page.url);
                const outcome = await driver.press(actor, link.id);
                presses++;
                const fail = (why: string) => broken.push({ persona: who, from: visit.key, action: link.id, why });
                problems.push(...driver.problems(actor).map((problem) => `${who} ${visit.key} ${link.id}: ${problem}`));
                if (!outcome.ok) {
                    fail(`refused ${outcome.refused}`);
                    continue;
                }
                if (outcome.state.page.component === 'Error') {
                    fail(`error page at ${nodeKey(outcome.state.page.url)}`);
                    continue;
                }
                relabels.push(...relabelled(here, outcome.state, link.id).map((line) => `${who} ${line}`));
                const key = nodeKey(outcome.state.page.url);
                seen.add(key);
                const next: Visit = {
                    persona: who,
                    key,
                    depth: visit.depth + 1,
                    path: [...visit.path, link.id],
                    state: outcome.state,
                };
                visits.push(next);
                const screen = signature(outcome.state);
                if (explored.has(screen)) continue;
                explored.add(screen);
                queue.push(next);
            }
        }
        if (cut || queue.length > 0)
            problems.push(`${who}: walk stopped after ${maxPresses} presses; pages behind it count as not reached`);
        return { visits, broken, problems, relabels };
    } finally {
        await driver.close(actor);
    }
}

/** Page components of the client (`resources/js/pages/**.tsx` without tests), as Inertia names them. */
export function pageComponents(dir = PAGES): string[] {
    const found: string[] = [];
    const visit = (path: string) => {
        for (const entry of readdirSync(path)) {
            const full = join(path, entry);
            if (statSync(full).isDirectory()) visit(full);
            else if (entry.endsWith('.tsx') && !entry.endsWith('.test.tsx'))
                found.push(relative(dir, full).slice(0, -4));
        }
    };
    visit(dir);
    return found.sort();
}

export interface ClickPathReport {
    /** Shortest click path to each page component, over all personas. */
    pages: { page: string; persona: string; depth: number; path: string[] }[];
    maxClickDepth: number;
    /** Page components no click from a start page reaches (data or roles the walk does not have). */
    notReached: string[];
    /** ISO 9241-110 controllability: a state without a visible link back to the start page. */
    withoutWayHome: string[];
    /** ISO 9241-110 conformity with user expectations: a control kept its label and target on the way to another page. */
    inconsistentLabels: string[];
    /** ISO 9241-110 self-descriptiveness: every page says where the person is. */
    untitled: string[];
    deadEnds: string[];
    brokenLinks: string[];
    problems: string[];
}

/** Pages that are no destination of a click: the error page. */
const NOT_A_DESTINATION = new Set(['Error']);

/** The pages active scenarios reach: the `expect.page` of their steps. */
export function scenarioPages(scenarios: Pick<Scenario, 'status' | 'steps'>[]): Set<string> {
    return new Set(
        scenarios
            .filter((scenario) => scenario.status === 'active')
            .flatMap((scenario) =>
                scenario.steps.flatMap((step) => ('expect' in step && step.expect.page ? [step.expect.page] : [])),
            ),
    );
}

/**
 * Every page is the goal of an active scenario or named in `pagesWithoutTask` with its issue; a named
 * page that has a scenario now, or that no longer exists, is a stale line.
 */
export function pagesWithoutTask(components: string[], reached: Set<string>, budgets: ClickPathBudgets): string[] {
    const listed = budgets.pagesWithoutTask;
    const found: string[] = [];
    for (const page of components) {
        if (NOT_A_DESTINATION.has(page) || reached.has(page)) continue;
        if (listed[page] === undefined)
            found.push(`${page}: the goal of no active scenario; add a scenario (e2e/scenarios) for its task`);
        else if (!/^#\d+$/.test(listed[page]!)) found.push(`${page}: pagesWithoutTask names an issue (#n)`);
    }
    for (const page of Object.keys(listed)) {
        if (reached.has(page)) found.push(`${page}: has a scenario now, drop it from pagesWithoutTask`);
        else if (!components.includes(page)) found.push(`${page}: no such page, drop it from pagesWithoutTask`);
    }
    return found;
}

export function evaluate(walks: Walk[], components: string[], byScenario: Set<string> = new Set()): ClickPathReport {
    const visits = walks.flatMap((w) => w.visits);
    const best = new Map<string, Visit>();
    for (const visit of visits) {
        const page = visit.state.page.component;
        const known = best.get(page);
        if (known === undefined || visit.depth < known.depth) best.set(page, visit);
    }
    const where = (visit: Visit) => `${visit.persona} ${visit.key}`;
    const signedIn = (visit: Visit) => visit.state.user !== null;
    return {
        pages: [...best.entries()]
            .map(([page, visit]) => ({ page, persona: visit.persona, depth: visit.depth, path: visit.path }))
            .sort((a, b) => a.depth - b.depth || a.page.localeCompare(b.page)),
        maxClickDepth: Math.max(0, ...[...best.values()].map((visit) => visit.depth)),
        notReached: components.filter(
            (page) => !best.has(page) && !byScenario.has(page) && !NOT_A_DESTINATION.has(page),
        ),
        withoutWayHome: visits
            .filter((visit) => signedIn(visit) && visit.depth > 0)
            .filter(
                (visit) =>
                    !visit.state.actions.some((a) => a.kind === 'link' && a.href === '/' && a.enabled && a.visible),
            )
            .map(where),
        inconsistentLabels: [...new Set(walks.flatMap((w) => w.relabels))],
        untitled: visits
            .filter((visit) => visit.state.page.title.trim() === '' || visit.state.page.title === 'Laravel')
            .map(where),
        deadEnds: visits
            .filter((visit) =>
                isDeadEnd({
                    page: visit.state.page.component,
                    url: visit.state.page.url,
                    actions: visit.state.actions,
                    messages: visit.state.messages,
                    fieldErrors: 0,
                }),
            )
            .map(where),
        brokenLinks: walks.flatMap((w) => w.broken.map((b) => `${b.persona} ${b.from} ${b.action}: ${b.why}`)),
        problems: walks.flatMap((w) => w.problems),
    };
}

/** Lower is better for every budget; each only tightens (CI compares with the base branch). */
export interface ClickPathBudgets {
    maxClickDepth: number;
    /**
     * The only pages no click and no active scenario reaches, each with its reason. A new page is not
     * in it, so it must be reached; a listed page that is reached again is a stale line.
     */
    notReached: Record<string, string>;
    withoutWayHome: number;
    inconsistentLabels: number;
    untitled: number;
    deadEnds: number;
    brokenLinks: number;
    problems: number;
    /** Steps a person needs at most for each scenario's task (its `optimalSteps` may not exceed it). */
    taskSteps: Record<string, number>;
    /**
     * Pages that are the goal of no active scenario yet, each with the issue that writes one. Every
     * other page is the `expect.page` of an active scenario, so a new page comes with its task.
     */
    pagesWithoutTask: Record<string, string>;
}

const COUNTED = ['withoutWayHome', 'inconsistentLabels', 'untitled', 'deadEnds', 'brokenLinks', 'problems'] as const;

export function breaches(report: ClickPathReport, budgets: ClickPathBudgets): string[] {
    const found: string[] = [];
    if (report.maxClickDepth > budgets.maxClickDepth) {
        found.push(`maxClickDepth ${report.maxClickDepth} (budget <= ${budgets.maxClickDepth})`);
    }
    for (const key of COUNTED) {
        if (report[key].length > budgets[key]) {
            found.push(`${key} ${report[key].length} (budget <= ${budgets[key]}): ${report[key].join('; ')}`);
        }
    }
    for (const page of report.notReached) {
        if (budgets.notReached[page] === undefined)
            found.push(`notReached ${page}: no click and no active scenario reaches it; link it or add a scenario`);
    }
    for (const page of Object.keys(budgets.notReached)) {
        if (!report.notReached.includes(page))
            found.push(`notReached ${page}: reached now, drop its line from e2e/clickpath-budgets.json`);
    }
    return found;
}

/** The scenarios' own step counts against `taskSteps`: every active task has a budget and keeps it. */
export function taskBreaches(scenarios: { name: string; optimalSteps: number }[], budgets: ClickPathBudgets): string[] {
    return scenarios.flatMap((scenario) => {
        const budget = budgets.taskSteps[scenario.name];
        if (budget === undefined) return [`${scenario.name}: no taskSteps budget in e2e/clickpath-budgets.json`];
        return scenario.optimalSteps > budget
            ? [`${scenario.name}: optimalSteps ${scenario.optimalSteps} > budget ${budget}`]
            : [];
    });
}

/** Budgets may only become stricter; a looser value needs the owner. */
export function loosenedPaths(base: ClickPathBudgets, next: ClickPathBudgets): string[] {
    const keys = ['maxClickDepth', ...COUNTED] as const;
    // `notReached` was a count before it named its pages; that older count is no budget any more.
    const numbers = keys.flatMap((key) => (next[key] > base[key] ? [`${key}: ${base[key]} -> ${next[key]}`] : []));
    const tasks = Object.entries(next.taskSteps).flatMap(([name, steps]) => {
        const old = base.taskSteps[name];
        return old !== undefined && steps > old ? [`taskSteps.${name}: ${old} -> ${steps}`] : [];
    });
    // The lists of exceptions only shrink: a page new in them is a looser budget. A base of the
    // older format (a count, no list) has nothing to compare.
    const added = (key: 'notReached' | 'pagesWithoutTask') => {
        const old = base[key];
        if (typeof old !== 'object' || old === null) return [];
        return Object.keys(next[key]).flatMap((page) => (page in old ? [] : [`${key}: ${page} added`]));
    };
    return [...numbers, ...tasks, ...added('notReached'), ...added('pagesWithoutTask')];
}

export function markdown(report: ClickPathReport, budgets: ClickPathBudgets, found: string[]): string {
    const list = (title: string, items: string[]) =>
        items.length === 0 ? [] : [`### ${title} (${items.length})`, '', ...items.map((item) => `- ${item}`), ''];
    return [
        '# Click paths',
        '',
        `Shortest click path from the start page to each page (okf/ai-control/ux-standards.md). Max depth ${report.maxClickDepth} (budget ${budgets.maxClickDepth}).`,
        '',
        '| Page | Persona | Clicks | Path |',
        '|---|---|---|---|',
        ...report.pages.map((p) => `| ${p.page} | ${p.persona} | ${p.depth} | ${p.path.join(' > ') || '(start)'} |`),
        '',
        ...list('Broken budgets', found),
        ...list('Not reached by a click', report.notReached),
        ...list('No way back to the start page', report.withoutWayHome),
        ...list('Controls that changed on the way', report.inconsistentLabels),
        ...list('Untitled pages', report.untitled),
        ...list('Dead ends', report.deadEnds),
        ...list('Broken links', report.brokenLinks),
        ...list('Problems', report.problems),
    ].join('\n');
}

if (import.meta.main) {
    const { values } = parseArgs({
        options: {
            host: { type: 'string', default: 'headless' },
            budgets: { type: 'string', default: BUDGETS },
            'check-budgets': { type: 'string' },
            out: { type: 'string', default: resolve(here, '../runs/clickpaths') },
            // A demo instance (`demo:seed --password-file F`): walk as these people too, with their roles.
            'demo-accounts': { type: 'string', default: '' },
            'demo-password-file': { type: 'string' },
        },
    });
    const budgets = JSON.parse(readFileSync(values.budgets, 'utf8')) as ClickPathBudgets;
    if (values['check-budgets'] !== undefined) {
        const base = JSON.parse(readFileSync(values['check-budgets'], 'utf8')) as ClickPathBudgets;
        const worse = loosenedPaths(base, budgets);
        for (const line of worse)
            console.log(`::error::clickpath-budgets.json loosened ${line}; loosening needs the owner`);
        process.exitCode = worse.length === 0 ? 0 : 1;
    } else {
        const driver: UiDriver = values.host === 'browser' ? new Driver() : new HeadlessDriver();
        try {
            const walks = [await walk(driver, 'guest'), await walk(driver, 'staff')];
            const people = values['demo-accounts'].split(',').filter((email) => email !== '');
            if (people.length > 0) {
                if (values['demo-password-file'] === undefined)
                    throw new Error('--demo-accounts needs --demo-password-file');
                const password = readFileSync(values['demo-password-file'], 'utf8').trim();
                for (const email of people) walks.push(await walk(driver, email, { email, password }));
            }
            const report = evaluate(walks, pageComponents(), scenarioPages(loadScenarios()));
            const found = breaches(report, budgets);
            mkdirSync(values.out, { recursive: true });
            writeFileSync(join(values.out, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
            writeFileSync(join(values.out, 'report.md'), markdown(report, budgets, found));
            for (const line of found) console.log(`budget broken: ${line}`);
            console.log(
                `${report.pages.length} pages reached, max ${report.maxClickDepth} clicks, ${report.notReached.length} not reached; ${join(values.out, 'report.md')}`,
            );
            process.exitCode = found.length === 0 ? 0 : 1;
        } finally {
            await driver.shutdown();
        }
    }
}
