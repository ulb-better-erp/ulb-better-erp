import AxeBuilder from '@axe-core/playwright';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #72 a user can see: a requirement with numbered sections is created, its next
// version gets an image with a marker, and the page lists the versions with what each changed and the
// markers in words. Rights, versions, approvals, REST and MCP are tested in tests/requirements.rs.

const own = 'Raum Team 1.1.1';
const screenshot = readFileSync(
    resolve(dirname(fileURLToPath(import.meta.url)), '../../src/bundles/requirements/demo-trefferliste.png'),
);

// The e2e account leads the central team, so it holds `requirements.write` through the role "Leitung".
test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

// req: ANF-01.1, ANF-07.1
test('a lead writes a requirement and marks an image in its next version', async ({ page }) => {
    // Unique per run and project: the projects share one database.
    const title = `Merkliste ${test.info().project.name} ${Date.now().toString(36)}`;
    await page.goto('/requirements');
    // Scoped: the form to submit through an intake has the same fields.
    const form = page.locator('form', { has: page.getByRole('heading', { name: 'Neue Anforderung' }) });
    await form.getByRole('combobox', { name: 'Raum', exact: true }).selectOption({ label: own });
    await form.getByRole('textbox', { name: 'Titel', exact: true }).fill(title);
    await form.getByLabel('Ziel (Abschnitt 1)').fill('Gemerkte Titel lassen sich exportieren.');
    await form.getByRole('button', { name: 'Anlegen' }).click();
    await expect(page).toHaveURL(/\/requirements\/\d+$/);
    await expect(page.getByRole('heading', { level: 1 })).toContainText(title);
    const sections = page.getByRole('list', { name: 'Abschnitte' });
    await expect(sections).toContainText('Gemerkte Titel lassen sich exportieren.');

    await page.getByRole('button', { name: 'Neue Version bearbeiten' }).click();
    await page.getByLabel('Bild zu Abschnitt 1 hochladen').setInputFiles({
        name: 'Trefferliste.png',
        mimeType: 'image/png',
        buffer: screenshot,
    });
    await page.getByLabel('Bildbeschreibung von Bild 1 in Abschnitt 1').fill('Trefferliste mit Suchfeld');
    await page.getByRole('combobox', { name: 'Form', exact: true }).selectOption('circle');
    await page.getByLabel('Anfang waagerecht').fill('600');
    await page.getByLabel('Anfang senkrecht').fill('20');
    await page.getByLabel('Ende waagerecht').fill('800');
    await page.getByLabel('Ende senkrecht').fill('120');
    await page.getByRole('textbox', { name: 'Beschriftung', exact: true }).fill('Suchen');
    await page.getByRole('button', { name: 'Markierung hinzufügen' }).click();
    await page.getByRole('button', { name: 'Abschnitt hinzufügen' }).click();
    await page.getByLabel('Text von Abschnitt 2').fill('Export als RIS und BibTeX.');
    await page.getByRole('button', { name: 'Als Version 2 speichern' }).click();

    await expect(page.getByRole('list', { name: 'Versionen' })).toContainText('neu: 2');
    await expect(page.getByRole('list', { name: 'Versionen' })).toContainText('geändert: 1');
    await expect(page.getByRole('img', { name: 'Trefferliste mit Suchfeld' })).toBeVisible();
    await expect(page.getByRole('list', { name: 'Markierungen im Bild' })).toContainText('Kreis: Suchen');
    await expect(sections).toContainText('Export als RIS und BibTeX.');

    // Version 1 stays as it was.
    await page.getByRole('link', { name: 'Version 1 ansehen' }).click();
    await expect(page.getByText('Sie sehen Version 1; die neueste ist 2.')).toBeVisible();
    await expect(page.getByRole('img', { name: 'Trefferliste mit Suchfeld' })).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

// Issue #74: who manages the space opens its intake; a requirement submitted through it shows where it came
// from. The intake is a singleton of the shared space, so every run gives it the same name and state.
test('a requirement is submitted through the open intake of a space', async ({ page }) => {
    const intake = 'Anforderungen an Team 1.1.1';
    const title = `Fernleihe ${test.info().project.name} ${Date.now().toString(36)}`;
    await page.goto('/requirements');
    const settings = page.getByRole('region', { name: 'Anlaufstellen für Einreichungen' });
    await settings.getByRole('textbox', { name: `Name der Anlaufstelle von ${own}` }).fill(intake);
    const open = settings.getByRole('switch', { name: `Nimmt Einreichungen an (${own})` });
    if ((await open.getAttribute('aria-checked')) !== 'true') await open.click();
    await settings.getByRole('button', { name: `Anlaufstelle von ${own} speichern` }).click();
    await expect(settings).toContainText(`Die Anlaufstelle „${intake}“ nimmt Einreichungen an.`);

    const form = page.locator('form', { has: page.getByRole('heading', { name: 'Anforderung einreichen' }) });
    await form.getByRole('combobox', { name: 'Anlaufstelle', exact: true }).selectOption({ label: intake });
    await form.getByRole('textbox', { name: 'Titel', exact: true }).fill(title);
    await form.getByRole('textbox', { name: 'Ziel (Abschnitt 1)' }).fill('Fernleihen im Konto sehen.');
    await form.getByRole('button', { name: 'Einreichen' }).click();
    await expect(page).toHaveURL(/\/requirements\/\d+$/);
    await expect(page.getByText(`Von Ihnen eingereicht über ${intake}`)).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 })).toContainText(title);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

// Issue #79: a lead links a Penpot design to a requirement; the link opens Penpot, nothing of it is copied.
// req: ANF-10.1
test('a lead links a Penpot design to a requirement', async ({ page }) => {
    const title = `Design ${test.info().project.name} ${Date.now().toString(36)}`;
    await page.goto('/requirements');
    const form = page.locator('form', { has: page.getByRole('heading', { name: 'Neue Anforderung' }) });
    await form.getByRole('combobox', { name: 'Raum', exact: true }).selectOption({ label: own });
    await form.getByRole('textbox', { name: 'Titel', exact: true }).fill(title);
    await form.getByLabel('Ziel (Abschnitt 1)').fill('Die Trefferliste folgt dem Design.');
    await form.getByRole('button', { name: 'Anlegen' }).click();
    await expect(page).toHaveURL(/\/requirements\/\d+$/);

    const designs = page.getByRole('region', { name: 'Designs in Penpot' });
    await expect(designs).toContainText('Noch kein Design verknüpft.');
    await designs
        .getByRole('textbox', { name: 'Adresse des Designs (design.penpot.app)' })
        .fill('https://design.penpot.app/#/view?file-id=502b4555-3f5f-807a-8008-846dcb0f4417');
    await designs.getByRole('textbox', { name: 'Titel des Designs' }).fill('Trefferliste');
    await designs.getByRole('button', { name: 'Design verknüpfen' }).click();
    const link = designs.getByRole('link', { name: 'Design „Trefferliste“ in Penpot öffnen' });
    await expect(link).toHaveAttribute('href', /file-id=502b4555/);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
