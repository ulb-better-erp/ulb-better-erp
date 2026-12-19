import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #369 a user can see: the holders of data_access.connections.clear keep the
// connections on one page, each kind with its clearance and its linked services; a link whose service's data
// class is above the clearance is shown as suspended there and as a problem on the service's catalog page.
// The demo (`core-connection-links`) links the OPAC (data class V2) to Grafana, which starts cleared for V1 only.
// The rules, every door (outbox, Grafana read, MCP answer) and REST/MCP parity are tested in
// tests/data_connection_links.rs. Runs in the desktop and the phone project.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'core-connection-links']);
});

async function navigation(page: Page) {
    if ((page.viewportSize()?.width ?? 0) < 768) await page.getByRole('button', { name: 'Menü' }).click();
    return page.getByRole('navigation', { name: 'Hauptnavigation' });
}

test('the connection list shows every kind and the suspended Grafana link', async ({ browser, baseURL }) => {
    const keeper = newAccount('Anbindungen');
    cli(['roles:bootstrap', keeper.email]);
    const page = await signIn(browser, baseURL, keeper);
    await page.goto('/');
    await (await navigation(page)).getByRole('link', { name: 'Anbindungen' }).click();
    await expect(page).toHaveURL(/\/data-connections$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Anbindungen');

    for (const kind of ['gitlab', 'mail', 'grafana', 'mcp-client']) {
        await expect(page.getByRole('region', { name: kind, exact: true })).toBeVisible();
    }
    await expect(page.getByRole('region', { name: 'gitlab', exact: true })).toContainText('Freigegeben bis V2');

    const grafana = page.getByRole('region', { name: 'grafana', exact: true });
    await expect(grafana).toContainText('Freigegeben bis V1');
    const opac = grafana
        .getByRole('list', { name: 'Verknüpfte Dienste' })
        .getByRole('listitem')
        .filter({ hasText: 'component:default/opac' });
    await expect(opac).toContainText('ausgesetzt');
    await expect(opac).toContainText('V2');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

test('a person without the key has neither the page nor its entry', async ({ browser, baseURL }) => {
    const page = await signIn(browser, baseURL, newAccount('OhneAnbindungen'));
    await page.goto('/');
    await expect((await navigation(page)).getByRole('link', { name: 'Anbindungen' })).toHaveCount(0);
    const response = await page.goto('/data-connections');
    expect(response?.status()).toBe(403);
});

test('the catalog page of a service shows its suspended connection as a problem', async ({ page }) => {
    await page.goto('/catalog');
    const entry = page
        .getByRole('list', { name: 'Einträge des Katalogs' })
        .getByRole('listitem')
        .filter({ has: page.getByRole('link', { name: '„OPAC“ öffnen' }) });
    await expect(entry).toContainText(/Anbindungen? ausgesetzt/);
    await entry.getByRole('link', { name: '„OPAC“ öffnen' }).click();

    await expect(page.getByRole('heading', { level: 1 })).toHaveText('OPAC');
    await expect(page.getByText(/^Anbindung an grafana ausgesetzt: .+/)).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
