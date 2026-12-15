import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #10 a user can see: spaces belong to teams, the
// navigation lists the spaces of the user's own organisation, not those of
// another institute; a space shows its services as sections. Hiding the slot
// of a switched-off bundle is tested in tests/spaces.rs, tests/chat.rs and
// tests/files.rs.

const own = 'Raum Team 1.1.1';
const foreign = 'Raum Team A.1';

// The spaces come from spaces.setup.ts; the e2e account joins the central team.
test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

async function navigation(page: Page) {
    if ((page.viewportSize()?.width ?? 0) < 768) await page.getByRole('button', { name: 'Menü' }).click();
    return page.getByRole('navigation', { name: 'Hauptnavigation' });
}

test('the navigation lists the spaces of the own organisation only', async ({ page }) => {
    await page.goto('/');
    const nav = await navigation(page);
    const spaces = nav.getByRole('region', { name: 'Räume' });
    await expect(spaces.getByRole('link', { name: own })).toBeVisible();
    await expect(nav.getByRole('link', { name: foreign })).toHaveCount(0);

    await spaces.getByRole('link', { name: own }).click();
    await expect(page).toHaveURL(/\/spaces\/\d+$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(own);
    await expect(page.getByText('Team: Team 1.1.1')).toBeVisible();
    await expect(page.getByText('Vertraulichkeitsklasse V2')).toBeVisible();
    // The chat bundle fills the slot "Chat" (#30).
    await expect(page.getByRole('list', { name: 'Bereiche' }).getByRole('link', { name: 'Chat' })).toBeVisible();
    // The bundle `files` (issue #33) fills the slot "Dateien".
    await expect(page.getByRole('list', { name: 'Bereiche' }).getByRole('link', { name: 'Dateien' })).toBeVisible();

    const nav2 = await navigation(page);
    await expect(nav2.getByRole('link', { name: own })).toHaveAttribute('aria-current', 'page');
});

// req: BRD-05.1
test('a space shows the services of its team as sections', async ({ page }) => {
    await page.goto('/');
    const nav = await navigation(page);
    await nav.getByRole('link', { name: own }).click();
    await expect(page).toHaveURL(/\/spaces\/\d+$/);
    const id = Number(new URL(page.url()).pathname.split('/').pop());

    // The managing member adds a service through the same command the MCP tool uses.
    // Unique per run too: a second run against the same database must not hit "already exists".
    const service = `Katalog ${test.info().testId.slice(0, 12)} ${test.info().project.name} ${Date.now().toString(36)}`;
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN')?.value ?? '';
    const response = await page.request.post(`/api/spaces/${id}/sections`, {
        data: { name: service },
        headers: { 'X-XSRF-TOKEN': decodeURIComponent(token), Accept: 'application/json' },
    });
    expect(response.status(), await response.text()).toBe(201);

    await page.reload();
    await expect(page.getByRole('list', { name: 'Services' }).getByText(service)).toBeVisible();
});

// req: ORG-01.1
test('a space of another institute is not found', async ({ page }) => {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    expect(spaces.map((space) => space.name)).toContain(own);
    expect(spaces.map((space) => space.name)).not.toContain(foreign);
    const response = await page.goto('/spaces/999999999');
    expect(response?.status()).toBe(404);
});

test('the space page has no accessibility violations', async ({ page }) => {
    await page.goto('/');
    const nav = await navigation(page);
    await nav.getByRole('link', { name: own }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(own);
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
});
