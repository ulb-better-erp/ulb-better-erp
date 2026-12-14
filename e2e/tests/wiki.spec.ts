import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #35 a user can see: the wiki of a team space, stored in the GitLab
// group wiki of the team, with pages written on the page. The e2e server has no GitLab, so a new
// page waits for it; GitLab's side (creation, changes, pages from GitLab) is tested against a fake
// GitLab in tests/wiki.rs.

const own = 'Raum Team 1.1.1';

// The space comes from spaces.setup.ts; the e2e account leads the team, so it holds `wiki.edit`
// through the role "Leitung". The team is linked to a GitLab group from the console (unchecked,
// since no GitLab is configured); a second local run finds the link.
test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    cli(['gitlab:link', 'Team 1.1.1', '9002', '--path', 'ulb-demo/katalogdienste']);
});

async function openWiki(page: Page) {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, 'the e2e account sees its team space').toBeDefined();
    await page.goto(`/spaces/${space?.id}`);
    await page.getByRole('list', { name: 'Bereiche' }).getByRole('link', { name: 'Wiki' }).click();
    await expect(page).toHaveURL(/\/wiki\/spaces\/\d+/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Wiki – ${own}`);
}

// req: CHT-08.1
test('a lead writes a page into the team wiki, which goes to GitLab', async ({ page }) => {
    await openWiki(page);
    await expect(page.getByText('Die Seiten liegen im GitLab-Wiki der Gruppe ulb-demo/katalogdienste.')).toBeVisible();
    // Unique per run: a second run against the same database finds the pages of the first.
    const title = `Protokoll ${test.info().project.name} ${Date.now().toString(36)}`;
    const form = page.getByRole('region', { name: 'Neue Seite' });
    await form.getByLabel('Titel').fill(title);
    await form.getByLabel('Text (Markdown)').fill('# Treffen\n\n- Katalogexport besprochen');
    await form.getByRole('button', { name: 'Seite anlegen' }).click();

    await expect(page).toHaveURL(/\?page=\d+/);
    const article = page.getByRole('article', { name: title });
    await expect(article.getByText('wartet auf GitLab')).toBeVisible();
    await expect(article.getByText('- Katalogexport besprochen')).toBeVisible();
    await expect(article.getByText(/Bearbeiten lässt sie sich, sobald GitLab sie hat/)).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Seiten' }).getByRole('link', { name: title })).toHaveAttribute(
        'aria-current',
        'page',
    );
});

test('the wiki page has no accessibility violations', async ({ page }) => {
    await openWiki(page);
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
});
