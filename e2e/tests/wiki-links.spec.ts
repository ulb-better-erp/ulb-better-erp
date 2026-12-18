import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #36 a user can see (CHT-06): a wiki page and a work item linked both ways,
// and the files of each side shown on the other, one level deep. Rights, limits, REST, MCP, the switches
// and "one level" against a second page are tested in tests/wiki_links.rs.

// The demo work items of Team 1.1.1 (demo set gitlab-sync); the e2e account leads the team, so it holds
// `wiki.edit` and `files.upload`. The team is linked to a GitLab group from the console (unchecked, no
// GitLab in e2e), so a new page waits for GitLab; it can be linked and hold files all the same.
const ITEM = 'Katalogexport beschleunigen';

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    cli(['gitlab:link', 'Team 1.1.1', '9002', '--path', 'ulb-demo/katalogdienste']);
    cli(['demo:seed', '--only', 'gitlab-sync']);
});

/** Opens the wiki of the e2e space and writes a page of its own; its title. */
async function newPage(page: Page): Promise<string> {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === OWN_SPACE);
    expect(space, 'the e2e account sees its team space').toBeDefined();
    await page.goto(`/wiki/spaces/${space?.id}`);
    // Unique per run: a second run against the same database finds the pages of the first.
    const title = `Export ${test.info().project.name} ${Date.now().toString(36)}`;
    const form = page.getByRole('region', { name: 'Neue Seite' });
    await form.getByLabel('Titel').fill(title);
    await form.getByRole('button', { name: 'Seite anlegen' }).click();
    await expect(page.getByRole('article', { name: title })).toBeVisible();
    return title;
}

function stamp(name: string): string {
    return `${name} ${test.info().project.name} ${Date.now().toString(36)}.txt`;
}

test('a page linked with a work item shows on both sides, each with the files of the other @CHT-06.1:817c', async ({
    page,
}) => {
    const title = await newPage(page);

    // Link the work item on the page.
    const items = page.getByRole('region', { name: 'Arbeitspakete' });
    await expect(items.getByText('Noch mit keinem Arbeitspaket verknüpft.')).toBeVisible();
    const select = items.getByLabel('Arbeitspaket verknüpfen');
    const value = await select.locator('option', { hasText: ITEM }).getAttribute('value');
    await select.selectOption(value ?? '');
    await items.getByRole('button', { name: 'Verknüpfen' }).click();
    const itemLink = items.getByRole('link', { name: new RegExp(`^WI-\\d+ ${ITEM}$`) });
    await expect(itemLink).toBeVisible();

    // Attach a file to the page.
    const files = page.getByRole('region', { name: 'Dateien der Seite' });
    const pageFile = stamp('Seite');
    await files
        .getByLabel(/Datei anhängen/)
        .setInputFiles({ name: pageFile, mimeType: 'text/plain', buffer: Buffer.from('Ablauf') });
    await files.getByRole('button', { name: 'Anhängen', exact: true }).click();
    await expect(files.getByRole('link', { name: `${pageFile} herunterladen` })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // The work item lists the page and the page's file.
    await itemLink.click();
    await expect(page).toHaveURL(/\/work-items\/\d+$/);
    const wiki = page.getByRole('main').getByRole('region', { name: 'Wikiseiten' });
    await expect(wiki.getByRole('link', { name: title })).toBeVisible();
    await expect(wiki.getByRole('link', { name: `${pageFile} herunterladen` })).toBeVisible();

    // A file attached to the work item shows on the page.
    const itemFiles = page.getByRole('main').getByRole('region', { name: 'Dateien' });
    const itemFile = stamp('Paket');
    await itemFiles
        .getByLabel(/Datei anhängen/)
        .setInputFiles({ name: itemFile, mimeType: 'text/plain', buffer: Buffer.from('Export') });
    await itemFiles.getByRole('button', { name: 'Anhängen', exact: true }).click();
    await expect(itemFiles.getByRole('link', { name: `${itemFile} herunterladen` })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await wiki.getByRole('link', { name: title }).click();
    await expect(page.getByRole('article', { name: title })).toBeVisible();
    const linked = page.getByRole('region', { name: 'Arbeitspakete' });
    await expect(linked.getByRole('link', { name: `${itemFile} herunterladen` })).toBeVisible();

    // Unlinking removes the work item from the page; the files stay where they are.
    await linked.getByRole('button', { name: /^Verknüpfung mit WI-\d+ lösen$/ }).click();
    await expect(linked.getByText('Noch mit keinem Arbeitspaket verknüpft.')).toBeVisible();
    await expect(
        page
            .getByRole('region', { name: 'Dateien der Seite' })
            .getByRole('link', { name: `${pageFile} herunterladen` }),
    ).toBeVisible();
});
