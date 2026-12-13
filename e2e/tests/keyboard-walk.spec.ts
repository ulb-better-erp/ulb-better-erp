import { type Page } from '@playwright/test';

import { uiState } from '../driver/bridge';
import { cli } from './cli';
import { expect, test } from './fixtures';
import { focusOrderProblems, tabStops, targetTooSmall } from './keyboard';
import { serverPagePaths } from './pages';

// Keyboard and pointer walk of the design system (#227; okf/design/checks.md).
// The actions come from the UI bridge (okf/ai-control/ui-bridge.md), not from a
// DOM scan. Per page, desktop and phone, light and dark:
// DS-A11Y-02 every enabled action and editable field is reached by Tab, once,
// in DOM order (2.1.1, 2.4.3), shows a focus indicator (2.4.7) and is not
// covered (2.4.11); DS-A11Y-03 / DS-CMP-06 targets at least 24 x 24 CSS px
// unless inline in running text (2.5.8); DS-CMP-04 a dialog closes on Escape
// and gives focus back to its opener.

interface Focused {
    id: string | null;
    indicator: boolean;
    covered: string | null;
}

/** The focused control's UI ID, whether its look differs from the blurred state, and what covers its centre. */
async function inspectFocus(page: Page): Promise<Focused> {
    return page.evaluate(() => {
        const element = document.activeElement as HTMLElement | null;
        const control = element?.closest<HTMLElement>('[data-ui-id]') ?? null;
        if (!element || !control || element === document.body) return { id: null, indicator: false, covered: null };
        const look = () => {
            const style = getComputedStyle(element);
            // Width and colour of an outline whose style is `none` change with focus but draw nothing.
            const outline =
                style.outlineStyle === 'none'
                    ? 'none'
                    : `${style.outlineStyle} ${style.outlineWidth} ${style.outlineColor}`;
            return `${outline} ${style.boxShadow} ${style.borderColor} ${style.backgroundColor}`;
        };
        const focused = look();
        const box = element.getBoundingClientRect();
        const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
        const covered =
            hit === null || element.contains(hit) || hit.contains(element)
                ? null
                : hit.tagName.toLowerCase() + (hit.id ? `#${hit.id}` : '');
        element.blur();
        const blurred = look();
        element.focus();
        return { id: control.dataset.uiId ?? null, indicator: focused !== blurred, covered };
    });
}

/** Box and running-text flag of every listed control, by UI ID. */
async function targets(page: Page, ids: string[]) {
    return page.evaluate((ids) => {
        return ids.map((id) => {
            const element = document.querySelector<HTMLElement>(`[data-ui-id="${CSS.escape(id)}"]`)!;
            const box = element.getBoundingClientRect();
            const parent = element.parentElement;
            const inline = getComputedStyle(element).display.startsWith('inline');
            const ownText = element.textContent?.trim().length ?? 0;
            const parentText = parent?.textContent?.trim().length ?? 0;
            return { id, width: box.width, height: box.height, inRunningText: inline && parentText > ownText + 10 };
        });
    }, ids);
}

async function openMenuOnPhone(page: Page) {
    const state = await uiState(page);
    const menu = state.actions.find((action) => action.id === 'shell.menu');
    if (menu?.visible && menu.enabled && menu.on !== true) await page.locator('[data-ui-id="shell.menu"]').click();
}

test('only enabled actions and editable fields are expected tab stops', () => {
    const state = {
        actions: [
            { id: 'on', enabled: true, visible: true },
            { id: 'off', enabled: false, visible: true },
        ],
        fields: [
            { id: 'edit', editable: true, visible: true },
            { id: 'disabled', editable: false, visible: true },
            { id: 'hidden', editable: true, visible: false },
        ],
    };
    expect(tabStops(state)).toEqual(['on', 'edit']);
});

test('focus order compares reached and listed IDs', () => {
    expect(focusOrderProblems(['a', 'b', 'c'], ['x', 'a', 'b', 'c'])).toEqual([]);
    expect(focusOrderProblems(['a', 'b'], ['a'])).toEqual(['b not reachable by Tab']);
    expect(focusOrderProblems(['a', 'b'], ['a', 'b', 'a'])).toEqual(['a reached twice']);
    expect(focusOrderProblems(['a', 'b'], ['b', 'a'])).toEqual(['Tab order b, a differs from DOM order a, b']);
    expect(targetTooSmall({ width: 24, height: 24 }, false)).toBe(false);
    expect(targetTooSmall({ width: 30, height: 20 }, false)).toBe(true);
    expect(targetTooSmall({ width: 30, height: 20 }, true)).toBe(false);
});

let paths: string[] = [];
test.beforeAll(() => {
    cli(['db:seed', 'organisation', '--force']);
    paths = serverPagePaths();
});

for (const visitor of ['signed in', 'signed out'] as const) {
    test.describe(visitor, () => {
        if (visitor === 'signed out') test.use({ storageState: { cookies: [], origins: [] } });
        for (const theme of ['light', 'dark'] as const) {
            test(`every page by keyboard and pointer, ${theme}`, async ({ page }, info) => {
                test.setTimeout(120_000);
                await page.addInitScript((value) => window.localStorage.setItem('ulb.theme', value), theme);
                // One page with badges in its text, so the walk meets a dialog and inline targets.
                const response = await page.request.get('/api/org/units', { headers: { accept: 'application/json' } });
                const units = response.ok() ? ((await response.json()) as { id: number; name: string }[]) : [];
                const team = units.find((unit) => unit.name === 'Team A.1');
                const walk = [...paths, ...(team ? [`/references/ORG-${team.id}`] : [])];
                const problems: string[] = [];

                for (const path of walk) {
                    const response = await page.goto(path);
                    if (
                        !(response?.headers()['content-type'] ?? '').startsWith('text/html') ||
                        new URL(page.url()).pathname !== path
                    )
                        continue;
                    await openMenuOnPhone(page);
                    const state = await uiState(page);
                    const listed = tabStops(state);
                    const domOrder = await page.evaluate(
                        (ids) =>
                            [...document.querySelectorAll<HTMLElement>('[data-ui-id]')]
                                .map((el) => el.dataset.uiId!)
                                .filter((id) => ids.includes(id)),
                        listed,
                    );
                    const where = `${path} ${visitor} ${theme} ${info.project.name}`;

                    // Tab from the top until focus comes back to the first control (or the limit).
                    // Start the sequential focus navigation at the top of the body, not after the menu button.
                    await page.evaluate(() => {
                        (document.activeElement as HTMLElement | null)?.blur();
                        document.body.tabIndex = -1;
                        document.body.focus();
                        document.body.removeAttribute('tabindex');
                    });
                    const reached: string[] = [];
                    for (let i = 0; i < domOrder.length * 2 + 20; i++) {
                        await page.keyboard.press('Tab');
                        const focused = await inspectFocus(page);
                        // Focus outside a registered control (page body, browser UI) is skipped, not an end.
                        if (focused.id === null) continue;
                        if (reached.length > 0 && focused.id === reached[0]) break;
                        reached.push(focused.id);
                        if (!focused.indicator)
                            problems.push(`DS-A11Y-02 ${where}: ${focused.id} shows no focus indicator (2.4.7)`);
                        if (focused.covered)
                            problems.push(`DS-A11Y-02 ${where}: ${focused.id} covered by ${focused.covered} (2.4.11)`);
                    }
                    for (const problem of focusOrderProblems(domOrder, reached))
                        problems.push(`DS-A11Y-02 ${where}: ${problem}`);

                    for (const target of await targets(
                        page,
                        state.actions.filter((a) => a.enabled && a.visible).map((a) => a.id),
                    )) {
                        if (targetTooSmall(target, target.inRunningText)) {
                            problems.push(
                                `DS-CMP-06 ${where}: ${target.id} is ${target.width.toFixed(1)} x ${target.height.toFixed(1)} CSS px (2.5.8)`,
                            );
                        }
                    }

                    // Every control that opens a dialog: Escape closes it and focus returns (DS-CMP-04).
                    for (const id of await page.evaluate(() =>
                        [...document.querySelectorAll<HTMLElement>('[data-ui-id][aria-haspopup="dialog"]')].map(
                            (el) => el.dataset.uiId!,
                        ),
                    )) {
                        const opener = page.locator(`[data-ui-id="${id}"]`);
                        if (!(await opener.isVisible())) continue;
                        await opener.focus();
                        await page.keyboard.press('Enter');
                        const dialog = page.locator('dialog[open]');
                        await expect(dialog, `${where}: ${id} opens a dialog`).toHaveCount(1);
                        await page.keyboard.press('Escape');
                        await expect(dialog, `DS-CMP-04 ${where}: Escape closes the dialog of ${id}`).toHaveCount(0);
                        const back = await page.evaluate(
                            () =>
                                (document.activeElement as HTMLElement | null)?.closest<HTMLElement>('[data-ui-id]')
                                    ?.dataset.uiId,
                        );
                        if (back !== id)
                            problems.push(`DS-CMP-04 ${where}: focus went to ${back ?? 'nothing'}, not back to ${id}`);
                    }
                }
                expect(problems).toEqual([]);
            });
        }
    });
}
