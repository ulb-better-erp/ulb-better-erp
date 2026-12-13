import AxeBuilder from '@axe-core/playwright';

import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issues #336 and #337 a user can see: the catalog lists the demo entities, filters by kind
// and words, and an entity page shows its relations from both ends and its catalog-info.yaml. The format
// rules, the store and REST/MCP parity are tested in crates/bundles/software-catalog and
// tests/software_catalog.rs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'software-catalog']);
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

test('an entity shows its relations from both ends and its catalog-info.yaml', async ({ page }) => {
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
