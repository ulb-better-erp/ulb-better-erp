import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #414 a user can see: the manual builder makes a line chart with no LLM provider,
// saves it, and the dashboard shows it after a reload, on desktop and phone. The drawing of every chart kind is
// tested in resources/js/bi/chart.test.ts, the gate of the pages in tests/bi_pages.rs. Without a configured
// warehouse (as here) a tile says so instead of drawing.

test.beforeAll(() => {
    // The OPAC dataset and model; Leitung of Team 1.1.1 holds the edit key and the V2 clearance there.
    cli(['demo:seed', '--only', 'bi-platform']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

test('the builder makes a line chart without any LLM, saved and shown after a reload @BI-12.1:850e', async ({
    page,
}, info) => {
    const title = `Tickets je Woche ${info.project.name}`;
    await page.goto('/bi');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Auswertungen');
    await page
        .getByRole('link', { name: /^Neue Auswertung in / })
        .first()
        .click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Auswertung zusammenstellen');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await page.getByLabel('Titel der Auswertung', { exact: true }).fill(title);
    await page.getByLabel('Titel der Kachel', { exact: true }).fill('Tickets je Woche');
    await page.getByLabel('Modell', { exact: true }).selectOption('opac_tickets_per_day');
    await page.getByLabel('Kennzahl', { exact: true }).selectOption('tickets');
    await page.getByLabel('Zeitraster', { exact: true }).selectOption('week');
    await page.getByLabel('Darstellung', { exact: true }).selectOption('line');
    await page.getByRole('button', { name: 'Kachel hinzufügen' }).click();
    await expect(page.getByRole('list', { name: 'Kacheln' })).toContainText('Tickets je Woche (Linie)');

    await page.getByRole('button', { name: 'Prüfen und Vorschau' }).click();
    await expect(page.getByRole('status')).toHaveText('Die Auswertung ist gültig.');
    await expect(page.getByRole('region', { name: 'Vorschau' })).toContainText('Tickets je Woche');

    await page.getByRole('button', { name: 'Auswertung speichern' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
    await page.reload();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
    await expect(page.getByRole('region', { name: 'Tickets je Woche' })).toBeVisible();
    await expect(page.getByText('Version 1')).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // A rerun on the same database saves another dashboard of the same title: find this one by its address.
    const saved = new URL(page.url()).pathname;
    await page.getByRole('link', { name: 'Zurück zu den Auswertungen' }).click();
    await expect(page.locator(`a[href="${saved}"]`)).toHaveAccessibleName(`Auswertung „${title}“ öffnen`);
});

test('a refused spec names the path and the rule', async ({ page }) => {
    await page.goto('/bi');
    await page
        .getByRole('link', { name: /^Neue Auswertung in / })
        .first()
        .click();
    await page.getByLabel('Titel der Auswertung', { exact: true }).fill('Ohne Kacheln');
    await page.getByRole('button', { name: 'Prüfen und Vorschau' }).click();
    await expect(page.getByRole('alert')).toContainText('tiles:');
});

// The provider's answer is recorded at the browser (no live model in CI); the server's side of the chat is tested in
// tests/bi_chat.rs (BI-16, BI-15.2). Here: the person asks, takes the proposal over, checks and saves it.
test('a chat proposal is taken over, checked and saved as a dashboard @BI-08.1:fc34', async ({ page }, info) => {
    const title = `Chat ${info.project.name}`;
    const proposal = {
        spec: 'ulb-dashboard/1',
        title,
        tiles: [
            {
                id: 't1',
                title: 'Tickets je Woche und Kanal',
                query: {
                    model: 'opac_tickets_per_day',
                    measures: ['tickets'],
                    dimensions: ['channel'],
                    time: { grain: 'week', range: 'last_90_days' },
                },
                chart: { kind: 'line', x: 'time', y: 'tickets', color: 'channel' },
            },
        ],
    };
    await page.route('**/api/bi/chat', (route) =>
        route.fulfill({ json: { answer: 'Eine Linie je Kanal.', proposal, stopped: null } }),
    );
    await page.goto('/bi');
    await page
        .getByRole('link', { name: /^Neue Auswertung in / })
        .first()
        .click();
    await page.getByLabel('Was möchten Sie sehen?').fill('Tickets pro Kanal der letzten 90 Tage als Linie');
    await page.getByRole('button', { name: 'Fragen' }).click();
    await expect(page.getByRole('list', { name: 'Bisheriger Chat' })).toContainText('Eine Linie je Kanal.');
    await page.getByRole('button', { name: 'Vorschlag übernehmen' }).click();
    await expect(page.getByRole('list', { name: 'Kacheln' })).toContainText('Tickets je Woche und Kanal (Linie)');
    await page.getByRole('button', { name: 'Prüfen und Vorschau' }).click();
    await expect(page.getByRole('status')).toHaveText('Die Auswertung ist gültig.');
    await page.getByRole('button', { name: 'Auswertung speichern' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
    await expect(page.getByRole('region', { name: 'Tickets je Woche und Kanal' })).toBeVisible();
});

// The demo's provider points at a local model that CI does not run, so the chat fails here and says so.
test('a chat without a reachable provider says so and the builder still works', async ({ page }) => {
    await page.goto('/bi');
    await page
        .getByRole('link', { name: /^Neue Auswertung in / })
        .first()
        .click();
    await page.getByLabel('Was möchten Sie sehen?').fill('Tickets je Kanal');
    await page.getByRole('button', { name: 'Fragen' }).click();
    await expect(page.getByRole('alert')).toContainText(/kein Sprachmodell eingerichtet|Der Chat ist fehlgeschlagen/);
    await expect(page.getByRole('button', { name: 'Kachel hinzufügen' })).toBeEnabled();
});
