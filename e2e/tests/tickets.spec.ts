import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { fill } from '../driver/bridge';
import { account } from './account';
import { cli } from './cli';
import { deskName, OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #49 a user can see: the team opens the desk of its space, a requester
// writes a request in the portal and reads the answer, the team sees the ticket in its queue and answers
// only in the platform. Rights, switch and REST/MCP parity are tested in tests/tickets.rs.

const own = OWN_SPACE;

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

/** The unique text of one request in this run. */
function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

/** The id of the own space. */
async function ownSpace(page: Page): Promise<number> {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    return space!.id;
}

/** Opens the desk of the own space under the name `IT-Service`. */
async function openDesk(page: Page): Promise<number> {
    const spaceId = await ownSpace(page);
    await page.goto(`/tickets/spaces/${spaceId}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Tickets – ${own}`);
    await page.getByRole('textbox', { name: 'Name für Anfragende' }).fill(deskName(own));
    const open = page.getByRole('switch', { name: 'Nimmt Anfragen an' });
    if ((await open.getAttribute('aria-checked')) !== 'true') await open.click();
    await page.getByRole('button', { name: 'Anlaufstelle speichern' }).click();
    await expect(page.getByText(`Die Anlaufstelle „${deskName(own)}“ nimmt Anfragen an.`)).toBeVisible();
    return spaceId;
}

// req: TKT-02.1, TKT-03.1, TKT-11.1
test('a request written in the portal reaches the team, who answers in the ticket', async ({ page }) => {
    const spaceId = await openDesk(page);
    const subject = unique('Drucker streikt');

    await page.goto('/tickets');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Anfragen');
    await page.getByRole('switch', { name: 'Anfrage an IT-Service schreiben' }).click();
    await page.getByRole('textbox', { name: 'Betreff' }).fill(subject);
    await page.getByRole('textbox', { name: 'Ihr Anliegen' }).fill('Der Drucker im Lesesaal druckt nicht.');
    await page.getByRole('button', { name: 'Anfrage senden' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toContainText(subject);
    await expect(page.getByText('Der Drucker im Lesesaal druckt nicht.')).toBeVisible();

    // The team's queue lists it; the answer appears in the ticket.
    await page.goto(`/tickets/spaces/${spaceId}`);
    await page.getByText(subject).waitFor();
    const link = page.getByRole('listitem').filter({ hasText: subject }).getByRole('link');
    await link.click();
    const answer = unique('Wir schauen nach');
    await page.getByRole('textbox', { name: 'Antwort' }).fill(answer);
    await page.getByRole('button', { name: 'Antwort senden' }).click();
    await expect(page.getByText(answer)).toBeVisible();
    await expect(page.getByRole('textbox', { name: 'Antwort' })).toHaveValue('');
    // Stored, not only shown; listed among the own requests.
    await page.reload();
    await expect(page.getByText(answer)).toBeVisible();
    await page.goto('/tickets');
    await expect(page.getByRole('list', { name: 'Meine Anfragen' }).getByText(subject)).toBeVisible();
});

test('an empty request is refused with a message', async ({ page }) => {
    await openDesk(page);
    await page.goto('/tickets');
    await page.getByRole('switch', { name: 'Anfrage an IT-Service schreiben' }).click();
    await page.getByRole('textbox', { name: 'Betreff' }).fill(unique('Leer'));
    // Only spaces: the browser accepts it, the server refuses it.
    await page.getByRole('textbox', { name: 'Ihr Anliegen' }).fill('   ');
    await page.getByRole('button', { name: 'Anfrage senden' }).click();
    await expect(page.getByRole('alert')).toContainText('Der Text ist leer.');
});

test('the AI bridge fills the text areas of a request', async ({ page }) => {
    await openDesk(page);
    await page.goto('/tickets');
    await page.getByRole('switch', { name: 'Anfrage an IT-Service schreiben' }).click();
    expect((await fill(page, 'tickets.body', 'Über die Brücke')).ok).toBe(true);
    await expect(page.getByRole('textbox', { name: 'Ihr Anliegen' })).toHaveValue('Über die Brücke');
});

test('portal, queue and ticket pass axe', async ({ page }) => {
    const spaceId = await openDesk(page);
    await page.goto('/tickets');
    await page.getByRole('switch', { name: 'Anfrage an IT-Service schreiben' }).click();
    await page.getByRole('textbox', { name: 'Betreff' }).fill(unique('Axe'));
    await page.getByRole('textbox', { name: 'Ihr Anliegen' }).fill('Prüfung der Seite.');
    await page.getByRole('button', { name: 'Anfrage senden' }).click();
    await expect(page.getByText('Prüfung der Seite.')).toBeVisible();
    const ticket = new URL(page.url()).pathname;
    for (const path of ['/tickets', `/tickets/spaces/${spaceId}`, ticket]) {
        await page.goto(path);
        const results = await new AxeBuilder({ page }).analyze();
        expect(results.violations, path).toEqual([]);
    }
});
