import AxeBuilder from '@axe-core/playwright';

import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// SLC-01 (issue 679) as a reader sees it: the lifecycle on the page of a service, with its phase, the eight practices,
// their FitSM process and what the phase offers. Which practice is offered in which phase, the gate and the start
// check are tested in tests/service_lifecycle.rs and its sibling programs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'service-catalog']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

async function open(page: Page, name: string) {
    await page.goto('/services');
    await page
        .getByRole('link', { name: `${name} öffnen`, exact: true })
        .first()
        .click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
    return page.getByRole('region', { name: 'Lebenszyklus' });
}

test('the page shows phase number, name and group @SLC-01.1:7cb2', async ({ page }) => {
    const idea = await open(page, 'Digitalisierung auf Abruf');
    await expect(idea.getByText('Phase 1 von 5: Idee (Service Creation) · Status In Vorbereitung')).toBeVisible();
    const design = await open(page, 'Discovery-Suche');
    await expect(design.getByText('Phase 3 von 5: Konzipieren (Service Engineering)', { exact: false })).toBeVisible();
    const operated = await open(page, 'Fernleihe');
    await expect(operated.getByText('Phase 5 von 5: Betreiben (Service Management) · Status Aktiv')).toBeVisible();
});

test('an operated service lists the eight practices @SLC-01.2:06fe', async ({ page }) => {
    const lifecycle = await open(page, 'Fernleihe');
    const rows = lifecycle.getByRole('row').filter({ has: page.getByRole('rowheader') });
    await expect(rows.getByRole('rowheader')).toHaveText([
        'Changes',
        'Probleme',
        'Releases',
        'Status und Wartung',
        'Verträge',
        'Reviews',
        'Stilllegung',
        'Wissen',
    ]);
    for (const row of await rows.all()) await expect(row.getByRole('cell').nth(1)).toHaveText('wird geführt');
    expect(
        (await new AxeBuilder({ page }).include('section[aria-labelledby="service-lifecycle-title"]').analyze())
            .violations,
    ).toEqual([]);
});

test('the retirement section names an announced or reached end, nothing due otherwise @SLC-01.9:a58f', async ({
    page,
}) => {
    const ending = await open(page, 'Mikrofilm-Lesegeräte');
    await expect(
        ending
            .getByRole('row', { name: /Stilllegung/ })
            .getByRole('cell')
            .nth(2),
    ).toHaveText('Abgekündigt');
    const ended = await open(page, 'Zettelkatalog');
    await expect(
        ended
            .getByRole('row', { name: /Stilllegung/ })
            .getByRole('cell')
            .nth(2),
    ).toHaveText('Außer Betrieb');
    // Out of service, every practice is read only, in words.
    const endedRows = ended.getByRole('row').filter({ has: page.getByRole('rowheader') });
    await expect(endedRows).toHaveCount(8);
    for (const row of await endedRows.all()) {
        await expect(row.getByRole('cell').nth(1)).toHaveText('nur lesbar');
    }
    const operated = await open(page, 'Fernleihe');
    await expect(
        operated
            .getByRole('row', { name: /Stilllegung/ })
            .getByRole('cell')
            .nth(2),
    ).toHaveText('Nichts fällig.');
});

test('an operated service keeps its persons and feedback @SLC-01.22:f0af', async ({ page }) => {
    await open(page, 'Fernleihe');
    await expect(page.getByRole('region', { name: 'Lebenszyklus' })).toBeVisible();
    const persons = page.getByRole('region', { name: 'Wer den Dienst trägt' });
    await expect(persons.getByText(': Product Owner', { exact: false }).first()).toBeVisible();
    const feedback = page.getByRole('region', { name: 'Rückmeldungen' });
    await expect(feedback.getByText('Noch keine Frage gestellt.')).toBeVisible();
});
