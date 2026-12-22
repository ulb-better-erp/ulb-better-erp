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
    cli(['demo:seed', '--only', 'core-ai-clients']);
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

// CLS-03.4: a person registers an MCP client for a model the admin listed (the demo lists `assistent`), sees its
// key once and revokes it. That the key works at the MCP door only is tested in tests/ai_clients.rs.
test('a person registers an MCP client, sees its key once and revokes it @CLS-03.4:f4a6', async ({
    browser,
    baseURL,
}) => {
    const page = await signIn(browser, baseURL, newAccount('KiClient'));
    await page.goto('/ai-clearance');
    const section = page.getByRole('region', { name: 'Meine KI-Clients' });
    await section.getByRole('textbox', { name: 'Name des Clients' }).fill('Laptop');
    await section.getByRole('combobox', { name: 'Modell' }).selectOption('assistent');
    await section.getByRole('button', { name: 'Client anlegen' }).click();
    await expect(section.getByRole('status')).toContainText(/ulbmcp_[A-Za-z0-9]{48}/);
    const client = section.getByRole('list', { name: 'Meine KI-Clients' }).getByRole('listitem');
    await expect(client).toHaveCount(1);
    await expect(client).toContainText('Laptop');
    await expect(client).toContainText('Modell assistent, freigegeben bis V1');
    await client.getByRole('button', { name: 'Client Laptop widerrufen' }).click();
    await expect(client).toContainText('widerrufen');
    await expect(client.getByRole('button')).toHaveCount(0);
    await page.reload();
    await expect(section.getByRole('status')).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
