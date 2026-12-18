import { readFileSync } from 'node:fs';

import type { UiAction, UiState } from '../driver/bridge';
import {
    BUDGETS,
    type ClickPathBudgets,
    type Visit,
    type Walk,
    breaches,
    evaluate,
    followable,
    loosenedPaths,
    nodeKey,
    pageComponents,
    pagesWithoutTask,
    relabelled,
    scenarioPages,
    signature,
    taskBreaches,
    walk,
} from '../driver/clickpaths';
import type { UiDriver } from '../driver/actors';
import { loadScenarios } from '../driver/run';
import { expect, test } from './fixtures';

// Click paths and their rules (okf/ai-control/ux-standards.md), on fixed input. The walk itself runs
// against a demo instance in the CI step "Click paths on demo data".

const budgets = JSON.parse(readFileSync(BUDGETS, 'utf8')) as ClickPathBudgets;

const link = (id: string, href: string, over: Partial<UiAction> = {}): UiAction => ({
    id,
    label: id,
    kind: 'link',
    enabled: true,
    visible: true,
    href,
    ...over,
});

const state = (component: string, url: string, actions: UiAction[], over: Partial<UiState> = {}): UiState => ({
    schema: 1,
    page: { component, url, title: component },
    user: 'Ann',
    zone: 'n',
    busy: false,
    actions,
    fields: [],
    messages: [],
    dialogs: [],
    ...over,
});

const home = link('shell.nav:home', '/');
const visit = (depth: number, s: UiState, persona = 'staff'): Visit => ({
    persona,
    key: nodeKey(s.page.url),
    depth,
    path: Array.from({ length: depth }, (_, i) => `step.${i}`),
    state: s,
});
const walkOf = (visits: Visit[], over: Partial<Walk> = {}): Walk => ({
    visits,
    broken: [],
    problems: [],
    relabels: [],
    ...over,
});

test('numbers in a path are one page; query keys count, their values do not', () => {
    expect(nodeKey('/work-items/12')).toBe('/work-items/{n}');
    expect(nodeKey('/spaces/2/items')).toBe('/spaces/{n}/items');
    expect(nodeKey('/wiki/spaces/2?page=4')).toBe('/wiki/spaces/{n}?page');
    expect(nodeKey('/catalog/component/default/opac')).toBe('/catalog/component/default/opac');
});

test('the walk follows visible, enabled links inside the app, one per target; never a button', () => {
    const s = state('Home', '/', [
        home,
        link('items.open:1', '/work-items/1'),
        link('items.open:2', '/work-items/2'),
        link('a.off', '/x', { enabled: false, reason: 'Kein Recht' }),
        link('a.hidden', '/y', { visible: false }),
        link('a.out', 'https://example.org/'),
        link('a.proto', '//example.org/'),
        { id: 'a.button', label: 'B', kind: 'button', enabled: true, visible: true },
    ]);
    expect(followable(s).map((l) => l.id)).toEqual(['shell.nav:home', 'items.open:1']);
});

test('a screen is its component and its controls without list keys', () => {
    const a = state('catalog/Show', '/catalog/a', [link('catalog.open:x', '/catalog/x'), link('catalog.docs', '/d')]);
    const b = state('catalog/Show', '/catalog/b', [link('catalog.open:y', '/catalog/y'), link('catalog.docs', '/e')]);
    const c = state('catalog/Show', '/catalog/c', [link('catalog.open:y', '/catalog/y')]);
    expect(signature(a)).toBe(signature(b));
    expect(signature(a)).not.toBe(signature(c));
});

test('controls that stay on the way to another page keep label and target; the pressed one may change', () => {
    const before = state('Home', '/', [home, link('shell.changelog', '/aenderungen', { label: 'Änderungen Neu' })]);
    const seen = state('changelog/Index', '/aenderungen', [
        home,
        link('shell.changelog', '/aenderungen', { label: 'Änderungen' }),
    ]);
    expect(relabelled(before, seen, 'shell.changelog')).toEqual([]);
    expect(relabelled(before, seen, 'shell.nav:home')).toHaveLength(1);
    const retargeted = state('Assigned', '/assigned', [link('shell.nav:home', '/start')]);
    expect(relabelled(before, retargeted, 'x.y')[0]).toContain('shell.nav:home');
    // The same page with other data (another catalog entry) is no change of page.
    const other = state('Home', '/?x', [link('shell.nav:home', '/', { label: 'Anders' })]);
    expect(relabelled(before, other, 'x.y')).toEqual([]);
});

test('depth is the shortest path over all walkers; pages no click reaches are named', () => {
    const start = visit(0, state('Home', '/', [home]));
    const deep = visit(3, state('catalog/Docs', '/catalog/a/docs', [home]), 'guest');
    const short = visit(2, state('catalog/Docs', '/catalog/b/docs', [home]));
    const report = evaluate([walkOf([start, deep]), walkOf([short])], ['Home', 'catalog/Docs', 'Search', 'Error']);
    expect(report.pages.map((p) => [p.page, p.depth, p.persona])).toEqual([
        ['Home', 0, 'staff'],
        ['catalog/Docs', 2, 'staff'],
    ]);
    expect(report.maxClickDepth).toBe(2);
    // The error page is no destination.
    expect(report.notReached).toEqual(['Search']);
});

test('the ISO 9241-110 rules find a page without a way back, an untitled page and a dead end', () => {
    const lost = visit(1, state('Assigned', '/assigned', [link('a.b', '/b')]));
    const untitled = visit(
        1,
        state('Search', '/search', [home], { page: { component: 'Search', url: '/search', title: 'Laravel' } }),
    );
    const dead = visit(2, state('tickets/Show', '/tickets/1', [link('a.c', '/c', { enabled: false, reason: 'Nein' })]));
    // A guest is not signed in: the sign-in page needs no way to the start page.
    const guest = visit(
        1,
        state('legal/Text', '/datenschutz', [], { user: null, messages: [{ kind: 'status', text: 'x' }] }),
        'guest',
    );
    const report = evaluate([walkOf([lost, untitled, dead, guest])], []);
    expect(report.withoutWayHome).toEqual(['staff /assigned', 'staff /tickets/{n}']);
    expect(report.untitled).toEqual(['staff /search']);
    expect(report.deadEnds).toEqual(['staff /tickets/{n}']);
});

test('a broken budget is named with its findings; budgets only tighten', () => {
    const report = evaluate(
        [
            walkOf([visit(4, state('X', '/x', [home]))], {
                broken: [{ persona: 'staff', from: '/', action: 'a.b', why: 'error page at /x' }],
            }),
        ],
        [],
    );
    const found = breaches(report, { ...budgets, maxClickDepth: 3, brokenLinks: 0 });
    expect(found[0]).toBe('maxClickDepth 4 (budget <= 3)');
    expect(found[1]).toContain('brokenLinks 1 (budget <= 0): staff / a.b: error page at /x');
    expect(loosenedPaths(budgets, budgets)).toEqual([]);
    expect(loosenedPaths(budgets, { ...budgets, maxClickDepth: budgets.maxClickDepth + 1 })).toHaveLength(1);
    const task = Object.keys(budgets.taskSteps)[0]!;
    const looser = { ...budgets, taskSteps: { ...budgets.taskSteps, [task]: budgets.taskSteps[task]! + 1 } };
    expect(loosenedPaths(budgets, looser)).toEqual([
        `taskSteps.${task}: ${budgets.taskSteps[task]} -> ${budgets.taskSteps[task]! + 1}`,
    ]);
});

test('every scenario, active or pending, has a step budget and keeps it (the maximum click path of its task)', () => {
    const scenarios = loadScenarios();
    expect(taskBreaches(scenarios, budgets)).toEqual([]);
    expect(taskBreaches([{ name: 'new-task', optimalSteps: 2 }], budgets)).toEqual([
        'new-task: no taskSteps budget in e2e/clickpath-budgets.json',
    ]);
    const [first] = scenarios;
    expect(taskBreaches([{ ...first!, optimalSteps: budgets.taskSteps[first!.name]! + 1 }], budgets)).toHaveLength(1);
    // A budget for a task that no longer exists is a stale line.
    expect(Object.keys(budgets.taskSteps).sort()).toEqual(scenarios.map((s) => s.name).sort());
});

test('the pages the walk measures against are the client pages', () => {
    const pages = pageComponents();
    expect(pages).toContain('Home');
    expect(pages).toContain('auth/Login');
    expect(pages.every((page) => !page.endsWith('.test'))).toBe(true);
});

test('a walk cut short by its press limit says so, instead of counting the rest as not reached', async () => {
    // Found in review of PR 393: the limit ended the walk silently.
    const pages = ['/a', '/b', '/c'];
    let at = '/';
    const page = (url: string) =>
        state(url === '/' ? 'Home' : `P${url}`, url, [home, ...pages.map((p) => link(`x.go:${p.slice(1)}`, p))]);
    const driver = {
        host: 'headless',
        journal: '',
        open: async () => ({ actor: 'a', state: page('/') }),
        close: async () => {},
        navigate: async (_: string, url: string) => page((at = url)),
        press: async (_: string, id: string) => {
            at = id === 'shell.nav:home' ? '/' : `/${id.split(':')[1]}`;
            return { ok: true, state: page(at) };
        },
        problems: () => [],
    } as unknown as UiDriver;
    expect((await walk(driver, 'staff', undefined, 10)).problems).toEqual([]);
    const cut = await walk(driver, 'staff', undefined, 1);
    expect(cut.problems).toEqual(['staff: walk stopped after 1 presses; pages behind it count as not reached']);
});

test('every page is the goal of an active scenario or named with its issue (#778)', () => {
    // The repository itself: a new page comes with its task scenario.
    expect(pagesWithoutTask(pageComponents(), scenarioPages(loadScenarios()), budgets)).toEqual([]);
    const listed = { ...budgets, pagesWithoutTask: { 'okr/Index': '#1', 'gone/Page': '#2', 'wiki/Index': 'later' } };
    const reached = scenarioPages([
        { status: 'active', steps: [{ press: 'a.b' }, { expect: { page: 'okr/Index' } }] },
        { status: 'pending', steps: [{ expect: { page: 'files/Index' } }] },
    ]);
    expect(pagesWithoutTask(['Error', 'okr/Index', 'files/Index', 'wiki/Index'], reached, listed)).toEqual([
        'files/Index: the goal of no active scenario; add a scenario (e2e/scenarios) for its task',
        'wiki/Index: pagesWithoutTask names an issue (#n)',
        'okr/Index: has a scenario now, drop it from pagesWithoutTask',
        'gone/Page: no such page, drop it from pagesWithoutTask',
    ]);
});

test('pages not reached are named one by one; a scenario reaches a page too (#778)', () => {
    const start = visit(0, state('Home', '/', [home]));
    const components = ['Home', 'Search', 'v4/Index', 'brand/New'];
    const report = evaluate([walkOf([start])], components, new Set(['Search']));
    expect(report.notReached).toEqual(['v4/Index', 'brand/New']);
    const named = { ...budgets, notReached: { 'v4/Index': '#780', 'old/Page': 'reached again' } };
    expect(breaches(report, named)).toEqual([
        'notReached brand/New: no click and no active scenario reaches it; link it or add a scenario',
        'notReached old/Page: reached now, drop its line from e2e/clickpath-budgets.json',
    ]);
    // The lists only shrink; a base with the older count compares nothing.
    const added = { ...budgets, notReached: { ...budgets.notReached, 'brand/New': 'x' } };
    expect(loosenedPaths(budgets, added)).toEqual(['notReached: brand/New added']);
    const moreTasks = { ...budgets, pagesWithoutTask: { ...budgets.pagesWithoutTask, 'brand/New': '#1' } };
    expect(loosenedPaths(budgets, moreTasks)).toEqual(['pagesWithoutTask: brand/New added']);
    const older = { ...budgets, notReached: 3 as unknown as Record<string, string> };
    expect(loosenedPaths(older, budgets)).toEqual([]);
});
