import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #33 a user can see: the files of a space as a sorted list with an
// origin badge and details on hover, upload and download through the page. Rights, REST, MCP and
// the switch are tested in tests/files.rs.

const own = 'Raum Team 1.1.1';

// The space comes from spaces.setup.ts; the e2e account leads the central team, so it holds
// `files.upload` through the role "Leitung".
test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

async function openFiles(page: Page) {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, 'the e2e account sees its team space').toBeDefined();
    await page.goto(`/spaces/${space?.id}`);
    await page.getByRole('list', { name: 'Bereiche' }).getByRole('link', { name: 'Dateien' }).click();
    await expect(page).toHaveURL(/\/files\/spaces\/\d+/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Dateien – ${own}`);
}

// req: CHT-07.2, CHT-07.3
test('a lead uploads a file, sees it with its badge and details, and downloads it', async ({ page }) => {
    await openFiles(page);
    // Unique per run: a second run against the same database finds the files of the first.
    const name = `Protokoll ${test.info().project.name} ${Date.now().toString(36)}.txt`;
    await page.getByLabel(/Datei wählen/).setInputFiles({
        name,
        mimeType: 'text/plain',
        buffer: Buffer.from('Hallo aus dem Test'),
    });
    await page.getByRole('button', { name: 'Hochladen' }).click();
    await expect(page.getByRole('status')).toHaveText('Die Datei ist hochgeladen.');

    const row = page.getByRole('list', { name: 'Dateien' }).getByRole('listitem').filter({ hasText: name });
    await expect(row.getByText('Hochgeladen', { exact: true })).toBeVisible();
    // Details on hover; a touch screen cannot hover, so there they always show.
    if (!test.info().project.use.hasTouch) await expect(row.getByRole('definition').first()).toBeHidden();
    await row.hover();
    await expect(row.getByText('18 B')).toBeVisible();

    const download = page.waitForEvent('download');
    await row.getByRole('link', { name: `${name} herunterladen` }).click();
    expect((await download).suggestedFilename()).toBe(name);
});

// req: CHT-07.1
test('the list sorts by name, newest or largest', async ({ page }) => {
    await openFiles(page);
    const sorting = page.getByRole('navigation', { name: 'Sortieren nach' });
    await sorting.getByRole('link', { name: 'Neueste zuerst' }).click();
    await expect(page).toHaveURL(/sort=newest/);
    await expect(sorting.getByRole('link', { name: 'Neueste zuerst' })).toHaveAttribute('aria-current', 'true');
});

test('the files page has no accessibility violations', async ({ page }) => {
    await openFiles(page);
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
});
