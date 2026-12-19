import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #73 a user can see (ANF-02): a section of a requirement leads to a work item,
// its merge request and the environments of its repository. Rights, stages, feedback, REST and MCP are tested
// in tests/requirement_chain.rs.

const own = 'Raum Team 1.1.1';
// The demo work item of Team 1.1.1 with a merge request on a review app (demo set gitlab-sync).
const item = 'Katalogexport beschleunigen';

// The e2e account leads the central team: it writes requirements and sees the team's work items.
test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    cli(['demo:seed', '--only', 'gitlab-sync']);
});

test('a section leads to a work item, its merge request and environments @ANF-02.1:9a8e', async ({ page }) => {
    const found = await (await page.request.get(`/api/search?q=${encodeURIComponent(item)}`)).text();
    const number = /\/work-items\/(\d+)/.exec(found)?.[1];
    expect(number, `the e2e account finds ${item}`).toBeDefined();

    // Unique per run and project: the projects share one database.
    const title = `Kette ${test.info().project.name} ${Date.now().toString(36)}`;
    await page.goto('/requirements');
    const form = page.locator('form', { has: page.getByRole('heading', { name: 'Neue Anforderung' }) });
    await form.getByRole('combobox', { name: 'Raum', exact: true }).selectOption({ label: own });
    await form.getByRole('textbox', { name: 'Titel', exact: true }).fill(title);
    await form.getByLabel('Ziel (Abschnitt 1)').fill('Der Katalog exportiert schneller.');
    await form.getByRole('button', { name: 'Anlegen' }).click();
    await expect(page).toHaveURL(/\/requirements\/\d+$/);

    const chain = page.getByRole('region', { name: 'Stand der Umsetzung' });
    await expect(chain).toContainText('Stand: Eingereicht');
    await chain.getByRole('combobox', { name: 'Abschnitt', exact: true }).selectOption('1');
    await chain.getByRole('textbox', { name: 'Nummer des Work Items (WI-…)' }).fill(`WI-${number}`);
    await chain.getByRole('button', { name: 'Work Item verknüpfen' }).click();
    await expect(chain.getByRole('link', { name: `WI-${number} ${item}` })).toBeVisible();
    await expect(chain.getByRole('link', { name: /^Merge Request !5 / })).toBeVisible();
    const environments = chain.getByRole('list', { name: `Umgebungen von WI-${number}` });
    await expect(environments.getByRole('link', { name: 'Umgebung production: available' })).toBeVisible();
    await expect(environments).toContainText('Review-App von !5');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
