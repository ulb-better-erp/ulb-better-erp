import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #285 a user can see (okf/design/components/command-palette.md, DS-NAV-05):
// Ctrl+K opens the palette on every page, the keyboard alone finds and runs a page, a command and a record,
// `>` (or Ctrl+Shift+P) shows only commands, Escape closes it and the focus returns.

const own = 'Raum Team 1.1.1';

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

const palette = (page: Page) => page.getByRole('dialog', { name: 'Befehle und Suche' });
const field = (page: Page) => page.getByRole('combobox', { name: 'Befehl, Seite oder Eintrag suchen' });

const button = (page: Page) => page.getByRole('button', { name: /^Befehle (Strg|Cmd)\+K$/ });

/** Presses `keys` once the page listens: the listener is set when the shell has mounted. */
async function press(page: Page, keys: string) {
    await expect(button(page)).toBeVisible();
    await expect(async () => {
        if (!(await palette(page).isVisible())) await page.keyboard.press(keys);
        await expect(palette(page)).toBeVisible();
    }).toPass();
    await expect(field(page)).toBeFocused();
}

const openWithKeys = (page: Page) => press(page, 'ControlOrMeta+k');

test('Ctrl+K finds a page by a few letters and Enter opens it', async ({ page }) => {
    await page.goto('/');
    await openWithKeys(page);
    const results = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        .analyze();
    expect(results.violations).toEqual([]);
    await field(page).fill('mzug');
    const option = palette(page).getByRole('option', { name: 'Mir zugewiesen' });
    await expect(option).toHaveAttribute('aria-selected', 'true');
    await expect(field(page)).toHaveAttribute('aria-activedescendant', (await option.getAttribute('id'))!);
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\/assigned$/);
    await expect(palette(page)).toBeHidden();
});

test('commands only: Ctrl+Shift+P runs the theme switch', async ({ page }) => {
    await page.goto('/');
    const before = await page.evaluate(() => document.documentElement.classList.contains('dark'));
    await press(page, 'ControlOrMeta+Shift+P');
    await expect(field(page)).toHaveValue('> ');
    await field(page).pressSequentially('dunk');
    await expect(palette(page).getByRole('group', { name: 'Seiten' })).toHaveCount(0);
    await expect(palette(page).getByRole('option', { name: /^Dunkles Design (an|aus)$/ })).toHaveAttribute(
        'aria-selected',
        'true',
    );
    await page.keyboard.press('Enter');
    await expect.poll(() => page.evaluate(() => document.documentElement.classList.contains('dark'))).toBe(!before);
});

test('records come from the server, grouped, and arrows move through them', async ({ page }) => {
    await page.goto('/');
    await openWithKeys(page);
    await field(page).fill('Team 1.1.1');
    const items = palette(page).getByRole('group', { name: 'Einträge' });
    const space = items.getByRole('option', { name: `${own} Räume` });
    await expect(space).toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: /Ergebnisse/ })).toHaveText(/\d+ Ergebnisse/);
    while ((await space.getAttribute('aria-selected')) !== 'true') await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(own);
});

test('the button opens it, Escape closes it and the focus returns', async ({ page }) => {
    await page.goto('/');
    await button(page).click();
    await expect(field(page)).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(palette(page)).toBeHidden();
    await expect(button(page)).toBeFocused();
});
