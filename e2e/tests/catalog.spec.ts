import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issues #336 to #340 a user can see: the catalog lists the demo entities, filters by kind
// and words, and an entity page shows its relations from both ends and its catalog-info.yaml. The format
// rules, the store and REST/MCP parity are tested in crates/bundles/software-catalog and
// tests/software_catalog.rs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'software-catalog']);
    // The demo gives the OPAC the owning team Team 1.1.1; its lead may edit the extra information (#338).
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

test('the catalog lists the demo entities and filters by kind and words', async ({ page }) => {
    await page.goto('/catalog');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Softwarekatalog');
    const list = page.getByRole('list', { name: 'Einträge des Katalogs' });
    await expect(list.getByRole('link', { name: '„OPAC“ öffnen' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await page.getByRole('navigation', { name: 'Art:' }).getByRole('link', { name: 'Schnittstelle' }).click();
    await expect(page).toHaveURL(/kind=api/);
    await expect(list.getByRole('listitem')).toHaveCount(3);
    await expect(list.getByRole('link', { name: '„Katalog-API“ öffnen' })).toBeVisible();

    await page.getByRole('navigation', { name: 'Art:' }).getByRole('link', { name: 'Alle' }).click();
    await expect(page).toHaveURL(/\/catalog$/);
    await page.getByLabel('Im Katalog suchen').fill('nachts');
    await page.getByRole('button', { name: 'Katalog durchsuchen' }).click();
    await expect(page).toHaveURL(/q=nachts/);
    await expect(list.getByRole('listitem')).toHaveCount(1);
    await expect(list.getByRole('link', { name: '„OAI-Harvester“ öffnen' })).toBeVisible();
});

test('an entity shows its relations from both ends and its catalog-info.yaml @CAT-05.1:4bde', async ({ page }) => {
    await page.goto('/catalog/component/default/opac');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('OPAC');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    await page.getByRole('region', { name: 'Nutzt' }).getByRole('link', { name: '„Katalog-API“ öffnen' }).click();

    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Katalog-API');
    const providers = page.getByRole('region', { name: 'Bereitgestellt von' });
    await expect(providers.getByRole('link', { name: '„Katalog-Backend“ öffnen' })).toBeVisible();
    await expect(
        page.getByRole('region', { name: 'Genutzt von' }).getByRole('link', { name: '„OPAC“ öffnen' }),
    ).toBeVisible();
    await expect(page.locator('pre')).toContainText('kind: API');
    await page.getByRole('link', { name: 'Zurück zum Katalog' }).click();
    await expect(page).toHaveURL(/\/catalog$/);
});

test('an entity whose file is gone stays as an orphan and says why', async ({ page }) => {
    await page.goto('/catalog');
    const sources = page.getByRole('region', { name: 'Probleme beim Einlesen' });
    await expect(sources).toContainText('demo/altkatalog');
    await expect(sources).toContainText('Datei fehlt');
    await page
        .getByRole('list', { name: 'Einträge des Katalogs' })
        .getByRole('link', { name: '„Alter Katalog“ öffnen' })
        .click();

    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alter Katalog');
    await expect(page.getByText('Verwaist: Die catalog-info.yaml fehlt im Repository.')).toBeVisible();
    await expect(page.getByRole('definition').filter({ hasText: 'Datei fehlt' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

test('the lead of the owning team edits the extra information of an entity @CAT-04.1:c47e', async ({ page }) => {
    await page.goto('/catalog/component/default/opac');
    const meta = page.getByRole('region', { name: 'Zusatzangaben' });
    // One confidentiality class each for data, software code, KPIs (the data class unless set) and documentation.
    await expect(meta.getByRole('definition').filter({ hasText: 'V2' })).toHaveCount(2);
    await expect(meta.getByRole('definition').filter({ hasText: 'V1' })).toHaveCount(2);
    await expect(meta.getByRole('definition').filter({ hasText: 'Team 1.1.1' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    const form = meta.getByRole('form', { name: 'Zusatzangaben bearbeiten' });
    await expect(form.getByLabel('Vertraulichkeitsklasse der Daten')).toHaveValue('V2');
    await expect(form.getByLabel('Vertraulichkeitsklasse des Softwarecodes')).toHaveValue('V1');
    await expect(form.getByLabel('Vertraulichkeitsklasse der Kennzahlen')).toHaveValue('V2');
    await expect(form.getByLabel('Vertraulichkeitsklasse der Dokumentation')).toHaveValue('V1');
    // One project edits: the form saves the whole list, so two parallel edits of the OPAC would overwrite each other.
    if (test.info().project.name !== 'desktop') return;
    const role = `Prüfung ${test.info().parallelIndex}-${Date.now()}`;
    await form.getByRole('button', { name: 'Stakeholder hinzufügen' }).click();
    const party = form.getByLabel('Person oder Team');
    await party.last().selectOption({ label: 'Team 1.1.1 (Organisationseinheit)' });
    await form.getByLabel('Rolle').last().fill(role);
    await form.getByRole('button', { name: 'Zusatzangaben speichern' }).click();
    await expect(meta.getByText(`Team 1.1.1: ${role}`)).toBeVisible();

    // Removing the row again leaves the demo as it was.
    const rows = await party.count();
    await form.getByRole('button', { name: `Eintrag ${rows} entfernen` }).click();
    await form.getByRole('button', { name: 'Zusatzangaben speichern' }).click();
    await expect(meta.getByText(`Team 1.1.1: ${role}`)).toHaveCount(0);
});

test('the lead of the owning team proposes a change as a merge request @CAT-03.1:ac4b', async ({ page }) => {
    // Issue 339: the demo file stands for the project of Team 1.1.1; without a GitLab the change waits in the outbox.
    await page.goto('/catalog/api/default/katalog-rest');
    const form = page.getByRole('form', { name: 'Änderung über GitLab vorschlagen' });
    await expect(form.getByLabel('Titel', { exact: true })).toHaveValue('Katalog-API');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await form.getByLabel('Titel', { exact: true }).fill(`Katalog-API ${test.info().project.name}-${Date.now()}`);
    await form.getByRole('button', { name: 'Merge Request vorschlagen' }).click();
    const changes = page.getByRole('list', { name: 'Änderungen über GitLab' });
    await expect(changes.getByText('Merge Request wird angelegt').first()).toBeVisible();
    // The catalog changes only once GitLab merges.
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Katalog-API');
});

test('the docs of a service open from its page and follow their navigation @CAT-01.1:8a8d', async ({ page }) => {
    // Issue 340: the demo set brings the OPAC's Markdown docs as if read from its GitLab project.
    await page.goto('/catalog/component/default/opac');
    await page.getByRole('link', { name: 'Dokumentation lesen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('OPAC-Handbuch');
    const article = page.getByRole('article');
    await expect(article.getByRole('img', { name: 'Aufbau des OPAC' })).toBeVisible();
    await expect(article.getByRole('table')).toContainText('Produktion');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    const nav = page.getByRole('navigation', { name: 'Inhalt von OPAC-Handbuch' });
    await expect(nav.getByRole('link', { name: 'Start' })).toHaveAttribute('aria-current', 'page');
    await nav.getByRole('link', { name: 'Suchindex' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Suchindex');
    await expect(page.getByRole('article').locator('pre')).toContainText('katalog index rebuild --full');

    // A link between pages stays in the docs, down to the heading it names.
    await page.getByRole('article').getByRole('link', { name: 'Handbuch' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('OPAC-Handbuch');
    await page.getByRole('article').getByRole('link', { name: 'Was tun bei Störungen?' }).click();
    await expect(page).toHaveURL(/page=betrieb(%2F|\/)stoerungen\.md#doc-erste-schritte$/);
    await expect(page.getByRole('heading', { name: 'Erste Schritte' })).toHaveAttribute('id', 'doc-erste-schritte');

    await page.getByRole('link', { name: 'Zurück zu „OPAC“' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('OPAC');
});

test('the docs of a service built elsewhere are linked out @CAT-01.2:3fb6', async ({ page }) => {
    await page.goto('/catalog/component/default/iiif-viewer/docs');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dokumentation: IIIF-Viewer');
    await expect(
        page.getByRole('link', { name: 'Dokumentation unter https://viewer.example.test/handbuch/ öffnen' }),
    ).toHaveAttribute('href', 'https://viewer.example.test/handbuch/');
});
