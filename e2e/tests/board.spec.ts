import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issues #26, #27 and #28 a user can see (BRD-01 to BRD-05): the space's board with its
// columns, the sub-columns "in Arbeit" and "fertig", the WIP limit in the header, and cards moved by
// keyboard and by drag and drop. Rights, the refused drop over a limit, the GitLab state and REST/MCP
// parity are tested in tests/board.rs.

// A demo work item of Team 1.1.1 (demo set gitlab-sync); the e2e account leads the team. It stays in
// open columns, so the specs that read it as "offen" keep doing so.
const TITLE = 'Katalogexport beschleunigen';
// The team's second open demo work item, for the order of a queue place (BRD-02.2).
const SECOND = 'Dubletten zusammenführen';
async function cardId(page: Page, title: string): Promise<string> {
    const href = await page.getByRole('link', { name: new RegExp(`${title} öffnen`) }).getAttribute('href');
    return (href ?? '').split('/').pop() ?? '';
}

async function moveTo(page: Page, id: string, target: string) {
    await page.getByRole('button', { name: `WI-${id} verschieben` }).click();
    await page
        .getByRole('group', { name: `Ziele für WI-${id}` })
        .getByRole('button', { name: `WI-${id} nach ${target}`, exact: true })
        .click();
}

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    // The demo board brings the queue lane "Dringend" with the merged cell "Eilt" (#27, #28).
    cli(['demo:seed', '--only', 'board']);
});

async function openBoard(page: Page) {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === OWN_SPACE);
    expect(space, 'the e2e account sees its team space').toBeDefined();
    await page.goto(`/spaces/${space?.id}`);
    await page.getByRole('link', { name: 'Board' }).first().click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Board – ${OWN_SPACE}`);
}

// A place of the first lane; its name starts with the lane when another spec seeded the demo lanes.
function part(page: Page, name: string) {
    return page.getByRole('region', { name: new RegExp(`^(Alle Karten · )?${name}$`) });
}

test('the space has a board with sub-columns, WIP limits and cards moved by keyboard and drag @BRD-03.1:dbbd', async ({
    page,
}, testInfo) => {
    // The card's place is one per space: one browser moves it, so two projects never race on it.
    test.skip(testInfo.project.name !== 'desktop', 'the shared demo card is moved by one project only');
    await openBoard(page);
    const columns = page.getByRole('table', { name: 'Spalten des Boards' });
    await expect(columns.getByRole('columnheader')).toHaveText([/Zeile/, /^Bereit/, /^In Arbeit/, /^Erledigt/]);
    await expect(columns.getByRole('columnheader', { name: /In Arbeit/ })).toContainText(/\d+ von 3 Karten/);
    // Only the split column has the sub-columns "in Arbeit" and "fertig".
    await expect(part(page, 'In Arbeit · in Arbeit')).toBeVisible();
    await expect(part(page, 'In Arbeit · fertig')).toBeVisible();
    for (const plain of ['Bereit', 'Erledigt']) {
        await expect(part(page, plain)).toBeVisible();
        await expect(part(page, `${plain} · (in Arbeit|fertig)`)).toHaveCount(0);
    }
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // Without a mouse: the card's button lists the targets. The demo board puts the card into
    // "In Arbeit · fertig" and this test leaves it in "Bereit"; "in Arbeit" is never its place, so the
    // target is offered on a fresh seed and on a rerun alike.
    const card = page.getByRole('link', { name: new RegExp(`${TITLE} öffnen`) });
    const id = ((await card.getAttribute('href')) ?? '').split('/').pop() ?? '';
    await page.getByRole('button', { name: `WI-${id} verschieben` }).click();
    await page
        .getByRole('group', { name: `Ziele für WI-${id}` })
        .getByRole('button', { name: new RegExp(`^WI-${id} nach (Alle Karten · )?In Arbeit · in Arbeit$`) })
        .click();
    await expect(part(page, 'In Arbeit · in Arbeit').getByRole('link', { name: new RegExp(TITLE) })).toBeVisible();

    // With a mouse: drag it back to "Bereit".
    await part(page, 'In Arbeit · in Arbeit')
        .getByRole('listitem')
        .filter({ hasText: TITLE })
        .dragTo(part(page, 'Bereit'));
    await expect(part(page, 'Bereit').getByRole('link', { name: new RegExp(TITLE) })).toBeVisible();
});

test('the board passes axe on every device', async ({ page }) => {
    await openBoard(page);
    await expect(page.getByRole('table', { name: 'Spalten des Boards' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

test('the compact density shows ID and title only and is remembered @BRD-04.3:2c4c', async ({ page }) => {
    await openBoard(page);
    // A checklist entry on the demo card, so the normal density has progress to show.
    const href = (await page.getByRole('link', { name: new RegExp(`${TITLE} öffnen`) }).getAttribute('href')) ?? '';
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN');
    const added = await page.request.post(`/api/checklists/WI-${href.split('/').pop()}`, {
        data: { text: `Dichte ${test.info().project.name}` },
        headers: token ? { 'x-xsrf-token': decodeURIComponent(token.value) } : {},
    });
    expect(added.ok(), await added.text()).toBe(true);
    await page.reload();
    const density = page.getByRole('switch', { name: 'Kompakte Karten' });
    if ((await density.getAttribute('aria-checked')) === 'true') await density.click();
    await expect(density).toHaveAttribute('aria-checked', 'false');
    await expect(page.getByText(/^Checkliste \d+\/\d+$/).first()).toBeVisible();
    await density.click();
    await expect(density).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByText(/^Checkliste \d+\/\d+$/)).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    await page.reload();
    await expect(page.getByRole('switch', { name: 'Kompakte Karten' })).toHaveAttribute('aria-checked', 'true');
});

test('a queue lane with a merged cell takes a card at a rank', async ({ page }, testInfo) => {
    // The reordering of several cards is the next test.
    test.skip(testInfo.project.name !== 'desktop', 'the shared demo card is moved by one project only');
    await openBoard(page);
    const table = page.getByRole('table', { name: 'Spalten des Boards' });
    await expect(table.getByRole('rowheader', { name: /Dringend/ })).toContainText('Prioritäten-Queue');
    await expect(table.getByRole('heading', { level: 2, name: /Verbunden: Eilt/ })).toContainText(/\d+ von 2 Karten/);
    const id = await cardId(page, TITLE);
    const cell = part(page, 'Dringend · Eilt');

    await moveTo(page, id, 'Dringend · Eilt');
    await expect(cell.getByRole('link', { name: new RegExp(TITLE) })).toBeVisible();
    await expect(cell.getByText('Platz 1')).toBeVisible();
    await expect(table.getByRole('heading', { level: 2, name: /Verbunden: Eilt/ })).toContainText(/[12] von 2 Karten/);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // Back where the first test expects it.
    await moveTo(page, id, 'Alle Karten · Bereit');
    await expect(cell.getByRole('link')).toHaveCount(0);
});

test('a manager reorders a queue place by keyboard and by drag @BRD-02.2:4cec', async ({ page }, testInfo) => {
    // Both open demo cards of the team go into the merged cell "Eilt"; one browser moves them.
    test.skip(testInfo.project.name !== 'desktop', 'the shared demo cards are moved by one project only');
    await openBoard(page);
    const cell = part(page, 'Dringend · Eilt');
    const first = await cardId(page, TITLE);
    const second = await cardId(page, SECOND);
    await moveTo(page, first, 'Dringend · Eilt');
    await expect(cell.getByRole('link', { name: new RegExp(TITLE) })).toBeVisible();
    await moveTo(page, second, 'Dringend · Eilt');
    const ranks = () => cell.getByRole('listitem').getByRole('link');
    await expect(ranks()).toHaveText([new RegExp(TITLE), new RegExp(SECOND)]);

    // Without a mouse: the second card moves one place up.
    await page.getByRole('button', { name: `WI-${second} verschieben` }).focus();
    await page.keyboard.press('Enter');
    await page.getByRole('button', { name: `WI-${second} einen Platz höher` }).focus();
    await page.keyboard.press('Enter');
    await expect(ranks()).toHaveText([new RegExp(SECOND), new RegExp(TITLE)]);
    await expect(cell.getByRole('listitem').filter({ hasText: SECOND })).toContainText('Platz 1');

    // With a mouse: the first card dropped on the second takes its place.
    await cell
        .getByRole('listitem')
        .filter({ hasText: TITLE })
        .dragTo(cell.getByRole('listitem').filter({ hasText: SECOND }));
    await expect(ranks()).toHaveText([new RegExp(TITLE), new RegExp(SECOND)]);
    await expect(cell.getByRole('listitem').filter({ hasText: TITLE })).toContainText('Platz 1');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // Back where the first test expects them.
    await moveTo(page, first, 'Alle Karten · Bereit');
    await moveTo(page, second, 'Alle Karten · Bereit');
    await expect(cell.getByRole('link')).toHaveCount(0);
});

test('a manager takes the columns from a field and goes back to the own columns @BRF-01.1:d8f8', async ({
    page,
}, testInfo) => {
    test.skip(testInfo.project.name !== 'desktop', 'the shared board is set up by one project only');
    await openBoard(page);
    const table = page.getByRole('table', { name: 'Spalten des Boards' });
    await page.getByRole('button', { name: 'Board einrichten' }).click();
    await page.getByLabel('Spalten aus Feld').selectOption({ label: 'Status' });
    await page.getByRole('button', { name: 'Definition speichern' }).click();
    await expect(page.getByText('Spalten aus: Status')).toBeVisible();
    await expect(table.getByRole('columnheader')).toHaveText([/Zeile/, /^Offen/, /^Erledigt/, /^Ohne Wert/]);
    await expect(part(page, 'Offen').getByRole('link', { name: new RegExp(TITLE) })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // Only "Offen" chosen: the closed card's column stays, marked.
    await page.getByRole('button', { name: 'Board einrichten' }).click();
    await page.getByLabel('Ausgewählte Werte').check();
    await page.getByRole('checkbox', { name: 'Offen' }).check();
    await page.getByRole('button', { name: 'Definition speichern' }).click();
    await expect(table.getByRole('columnheader', { name: /Erledigt/ })).toContainText('nicht ausgewählt');
    await expect(table.getByRole('columnheader', { name: /^Offen/ })).not.toContainText('nicht ausgewählt');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await page.getByRole('button', { name: 'Board einrichten' }).click();
    await page.getByLabel('Spalten aus Feld').selectOption({ label: 'Eigene Spalten' });
    await page.getByRole('button', { name: 'Definition speichern' }).click();
    await expect(table.getByRole('columnheader')).toHaveText([/Zeile/, /^Bereit/, /^In Arbeit/, /^Erledigt/]);
    await expect(page.getByText(/^Spalten aus:/)).toHaveCount(0);
});
