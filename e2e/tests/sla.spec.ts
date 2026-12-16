import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { deskName, OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #47 a user can see: holders of the catalog's role keep the categories with their
// flow and SLA on one page, and the team sets a ticket's category, which sets the SLA deadline. Rights, the
// deadline in service hours with a fixed clock, the flow a category picks and REST/MCP parity are tested in
// crates/bundles/sla-workflows and tests/sla_workflows.rs.

const own = OWN_SPACE;

test.beforeAll(() => {
    cli(['db:seed', 'organisation', '--force']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

async function openDesk(page: Page): Promise<void> {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN');
    const response = await page.request.put(`/api/spaces/${space!.id}/tickets/desk`, {
        data: { name: deskName(own), open: true },
        headers: token ? { 'x-xsrf-token': decodeURIComponent(token.value) } : {},
    });
    expect(response.ok(), await response.text()).toBe(true);
}

// req: TKT-08.3, TKT-07.3
test('the catalog keeps categories and a ticket takes its deadline from its category', async ({
    page,
    browser,
    baseURL,
}) => {
    const keeper = newAccount('Katalog');
    cli(['roles:bootstrap', keeper.email]);
    const catalog = await signIn(browser, baseURL, keeper);
    const name = unique('Scanner');
    await catalog.goto('/sla-categories');
    await expect(catalog.getByRole('heading', { level: 1 })).toHaveText('Kategorien und SLAs');
    const form = catalog.getByRole('form', { name: 'Neue Kategorie' });
    await form.getByLabel('Name').fill(name);
    await form.getByLabel('Zeit bis zur Erledigung (Stunden)').fill('2');
    await form.getByLabel('Die Zeit läuft').selectOption('always');
    await form.getByRole('button', { name: 'Speichern' }).click();
    const entry = catalog.getByRole('list', { name: 'Kategorien' }).getByRole('listitem').filter({ hasText: name });
    await expect(entry).toContainText('Frist: 2 Stunden rund um die Uhr');
    await expect(entry).toContainText('Ablauf: Standardablauf für Anfragen');
    expect((await new AxeBuilder({ page: catalog }).analyze()).violations).toEqual([]);

    await entry.getByRole('button', { name: `${name} ändern` }).click();
    const edit = catalog.getByRole('form', { name: `Kategorie „${name}“ ändern` });
    await edit.getByLabel('Die Zeit läuft').selectOption('service_hours');
    await edit.getByLabel('Feiertage (z. B. 24.12.2026, eine pro Zeile oder mit Komma)').fill('Heiligabend');
    await edit.getByRole('button', { name: 'Speichern' }).click();
    await expect(edit.getByRole('alert')).toHaveText('„Heiligabend“ ist kein Datum. Bitte wie 24.12.2026 angeben.');
    await edit.getByLabel('Die Zeit läuft').selectOption('always');
    await edit.getByLabel('Zeit bis zur Erledigung (Stunden)').fill('4');
    await edit.getByRole('button', { name: 'Speichern' }).click();
    await expect(entry).toContainText('Frist: 4 Stunden rund um die Uhr');

    // A requester writes; the team sets the category on the ticket.
    await openDesk(page);
    const rita = await signIn(browser, baseURL, newAccount('Anfrage'));
    const subject = unique('Scanner kaputt');
    await rita.goto('/tickets');
    await rita.getByRole('switch', { name: `Anfrage an ${deskName(own)} schreiben` }).click();
    await rita.getByRole('textbox', { name: 'Betreff' }).fill(subject);
    await rita.getByRole('textbox', { name: 'Ihr Anliegen' }).fill('Der Scanner scannt nicht.');
    await rita.getByRole('button', { name: 'Anfrage senden' }).click();
    await expect(rita.getByRole('heading', { level: 1 })).toContainText(subject);
    await page.goto(new URL(rita.url()).pathname);
    const panel = page.getByRole('region', { name: 'Kategorie' });
    await panel.getByRole('combobox', { name: 'Kategorie' }).selectOption({ label: name });
    await panel.getByRole('button', { name: 'Kategorie setzen' }).click();
    await expect(panel).toContainText('Die Kategorie bestimmt Ablauf und Frist: 4 Stunden rund um die Uhr');
    await expect(page.getByText(/^Frist .* \(aus dem SLA\)$/)).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // The requester never reads the category.
    await rita.reload();
    await expect(rita.getByRole('region', { name: 'Kategorie' })).toHaveCount(0);

    await catalog.goto('/sla-categories');
    await entry.getByRole('button', { name: `${name} entfernen` }).click();
    await expect(entry).toHaveCount(0);
});
