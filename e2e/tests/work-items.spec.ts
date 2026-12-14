import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #22 a user can see (WI-01, WI-08, WI-11): a click on a card shows the
// short info, "Groß öffnen" the full page with thread, details, GitLab and files side by side; the
// detail mode (quick view, docked bottom, full page) is chosen and remembered. Rights, REST, MCP and
// the switches are tested in tests/work_item_page.rs.

// The demo work items of Team 1.1.1 (demo set gitlab-sync); the e2e account leads the team, so it
// sees them and holds `files.upload` in the team's space.
const TITLE = 'Katalogexport beschleunigen';

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    cli(['demo:seed', '--only', 'gitlab-sync']);
});

async function openCards(page: Page) {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === OWN_SPACE);
    expect(space, 'the e2e account sees its team space').toBeDefined();
    await page.goto(`/work-items/spaces/${space?.id}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Arbeitspakete – ${OWN_SPACE}`);
}

function card(page: Page) {
    return page.getByRole('list', { name: 'Arbeitspakete' }).getByRole('button', { name: new RegExp(TITLE) });
}

function mode(page: Page, name: string) {
    return page.getByRole('group', { name: 'Details öffnen als' }).getByRole('button', { name });
}

// req: WI-01.1
test('a click on a card shows the short info, "Groß öffnen" the full page', async ({ page }) => {
    await openCards(page);
    await mode(page, 'Kurzansicht').click();
    await card(page).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('heading', { name: new RegExp(TITLE) })).toBeVisible();
    await expect(dialog.getByRole('link', { name: 'Issue in GitLab öffnen' })).toHaveAttribute(
        'href',
        /gitlab\.example\.test/,
    );
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    await dialog.getByRole('link', { name: 'Groß öffnen' }).click();
    await expect(page).toHaveURL(/\/work-items\/\d+$/);
    await expect(page.getByRole('heading', { level: 1 })).toContainText(TITLE);
});

// req: WI-11.1
test('the full page shows thread, details, GitLab and files side by side', async ({ page }) => {
    await openCards(page);
    await mode(page, 'Ganze Seite').click();
    await card(page).click();
    await expect(page).toHaveURL(/\/work-items\/\d+$/);
    const main = page.getByRole('main');
    for (const panel of ['Thread', 'Details', 'GitLab', 'Dateien']) {
        await expect(main.getByRole('region', { name: panel })).toBeVisible();
    }
    // Side by side on a wide screen: thread and details start on the same line.
    if ((page.viewportSize()?.width ?? 0) >= 1280) {
        const thread = await main.getByRole('region', { name: 'Thread' }).boundingBox();
        const details = await main.getByRole('region', { name: 'Details' }).boundingBox();
        expect(thread?.y).toBe(details?.y);
    }
    await expect(
        main.getByRole('region', { name: 'GitLab' }).getByRole('link', { name: 'Issue in GitLab öffnen' }),
    ).toBeVisible();
    const files = main.getByRole('region', { name: 'Dateien' });
    const name = `Notiz ${test.info().project.name} ${Date.now().toString(36)}.txt`;
    await files
        .getByLabel(/Datei anhängen/)
        .setInputFiles({ name, mimeType: 'text/plain', buffer: Buffer.from('Hallo') });
    await files.getByRole('button', { name: 'Anhängen', exact: true }).click();
    await expect(files.getByRole('link', { name: `${name} herunterladen` })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

// req: WI-08.1
test('the docked mode shows the short info below the cards and is remembered', async ({ page }) => {
    await openCards(page);
    await mode(page, 'Unten angedockt').click();
    await card(page).click();
    await expect(page.getByRole('dialog')).toBeHidden();
    const docked = page.getByRole('region', { name: new RegExp(TITLE) });
    await expect(docked.getByRole('link', { name: 'Groß öffnen' })).toBeVisible();
    await docked.getByRole('button', { name: 'Schließen' }).click();
    await expect(docked).toBeHidden();
    await page.reload();
    await expect(mode(page, 'Unten angedockt')).toHaveAttribute('aria-pressed', 'true');
    await expect(mode(page, 'Kurzansicht')).toHaveAttribute('aria-pressed', 'false');
});

// Issue #23 (WI-04, WI-05, WI-07): links with a blocked hint, a checklist, the flow and the timeline.

async function openFull(page: Page, title: string) {
    await openCards(page);
    await mode(page, 'Ganze Seite').click();
    await page
        .getByRole('list', { name: 'Arbeitspakete' })
        .getByRole('button', { name: new RegExp(title) })
        .click();
    await expect(page).toHaveURL(/\/work-items\/\d+$/);
}

// req: WI-05.2
test('a link "blockiert" marks the other card as blocked until it is removed', async ({ page }) => {
    // Both projects would link the same two demo work items at once.
    test.skip(test.info().project.name !== 'desktop', 'one project links the shared demo items');
    const other = 'Normdaten nachladen';
    await openCards(page);
    await mode(page, 'Ganze Seite').click();
    const otherCard = page
        .getByRole('list', { name: 'Arbeitspakete' })
        .getByRole('button', { name: new RegExp(other) });
    const number = /WI-(\d+)/.exec((await otherCard.getAttribute('aria-label')) ?? '')?.[1] ?? '';
    await openFull(page, TITLE);
    const links = page.getByRole('main').getByRole('region', { name: 'Verknüpfungen' });
    await links.getByRole('textbox', { name: /Nummer eines Arbeitspakets/ }).fill(number);
    await links.getByRole('button', { name: 'Verknüpfen als: blockiert' }).click();
    await expect(links.getByRole('link', { name: `WI-${number} ${other}` })).toBeVisible();
    await openCards(page);
    await expect(
        page
            .getByRole('list', { name: 'Arbeitspakete' })
            .getByRole('button', { name: new RegExp(`${other}.*Blockiert`) }),
    ).toBeVisible();
    await openFull(page, other);
    const fromOther = page.getByRole('main').getByRole('region', { name: 'Verknüpfungen' });
    await expect(fromOther.getByText('Blockiert', { exact: true })).toBeVisible();
    await expect(fromOther.getByText('wird blockiert von', { exact: true })).toBeVisible();
    await fromOther.getByRole('button', { name: /Verknüpfung mit WI-\d+ entfernen/ }).click();
    await expect(fromOther.getByText('Noch keine Verknüpfungen.')).toBeVisible();
});

// req: WI-04.3, WI-07.1
test('a checklist is kept on the full page, and the history shows flow and events', async ({ page }) => {
    await openFull(page, TITLE);
    const main = page.getByRole('main');
    const checklist = main.getByRole('region', { name: 'Checkliste' });
    const text = `Prüfen ${test.info().project.name} ${Date.now().toString(36)}`;
    await checklist.getByRole('textbox', { name: 'Neuer Eintrag' }).fill(text);
    await checklist.getByRole('button', { name: 'Hinzufügen' }).click();
    const box = checklist.getByRole('checkbox', { name: text });
    await expect(box).not.toBeChecked();
    await box.check();
    await expect(box).toBeChecked();
    await expect(checklist.getByText(/\d+ von \d+ erledigt/)).toBeVisible();
    await checklist.getByRole('button', { name: `Eintrag „${text}“ entfernen` }).click();
    await expect(checklist.getByRole('checkbox', { name: text })).toHaveCount(0);
    const history = main.getByRole('region', { name: 'Verlauf' });
    await expect(history.getByText('Durchlaufzeit')).toBeVisible();
    await expect(history.getByText('Flusseffizienz')).toBeVisible();
    await expect(history.getByRole('heading', { name: 'Ereignisse' })).toBeVisible();
    await expect(
        history.getByRole('list', { name: 'Ereignisse' }).or(history.getByText('Noch keine Ereignisse.')),
    ).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
