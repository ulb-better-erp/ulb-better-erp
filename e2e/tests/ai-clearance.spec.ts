import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// CLS-03.14: every signed-in person finds the page "Welche KI darf was" in the navigation; it shows each model
// the platform can send to (the demo provider `lokal` with `llama3.2`, cleared for V1) and the MCP door against
// the classes of the zone. The gate and the log behind it are tested in tests/ai_calls.rs. Runs in the desktop
// and the phone project.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'bi-platform']);
});

async function navigation(page: Page) {
    if ((page.viewportSize()?.width ?? 0) < 768) await page.getByRole('button', { name: 'Menü' }).click();
    return page.getByRole('navigation', { name: 'Hauptnavigation' });
}

test('every member sees which model may get which class @CLS-03.14:7ea8', async ({ browser, baseURL }) => {
    const page = await signIn(browser, baseURL, newAccount('KiFreigaben'));
    await page.goto('/');
    await (await navigation(page)).getByRole('link', { name: 'KI-Freigaben' }).click();
    await expect(page).toHaveURL(/\/ai-clearance$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Welche KI darf was');

    const table = page.getByRole('table', { name: 'Modelle und Klassen' });
    const header = table.getByRole('row').first();
    await expect(header).toContainText('V1');
    await expect(header).toContainText('V2');
    await expect(header).not.toContainText('V3');
    const model = table.getByRole('row').filter({ hasText: 'llama3.2' });
    await expect(model.getByRole('cell').nth(0)).toHaveText('llm-lokal');
    await expect(model.getByRole('cell').nth(1)).toHaveText('V1');
    await expect(model.getByRole('cell').nth(2)).toHaveText('erlaubt');
    await expect(model.getByRole('cell').nth(3)).toHaveText('nicht erlaubt');
    const door = table.getByRole('row').filter({ hasText: 'MCP-Clients' });
    await expect(door.getByRole('cell').nth(0)).toHaveText('mcp-client');
    await expect(door.getByRole('cell').nth(1)).toHaveText('V2');
    await expect(door.getByRole('cell').nth(2)).toHaveText('erlaubt');
    await expect(door.getByRole('cell').nth(3)).toHaveText('erlaubt');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
