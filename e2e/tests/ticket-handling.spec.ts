import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import AxeBuilder from '@axe-core/playwright';
import { type Browser, type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { deskName, OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #50 a user can see: the team keeps text blocks with placeholders and
// inserts them filled in; an internal note is shown to the team and never to the requester; the team
// sets the status and a deadline by hand. Rights, the SLA's deadline and REST/MCP parity are tested in
// tests/tickets_handling.rs.

const own = OWN_SPACE;
const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const auth = resolve(here, '../.auth');

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

/** The unique text of one run. */
function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

/** A requester outside every unit, through `user:create`, signed in in a context of its own. */
async function requester(browser: Browser, baseURL: string | undefined): Promise<Page> {
    const email = `e2e-anfrage-${randomBytes(6).toString('hex')}@example.test`;
    const password = randomBytes(18).toString('hex');
    mkdirSync(auth, { recursive: true });
    const file = join(auth, `password-${randomBytes(4).toString('hex')}`);
    writeFileSync(file, password, { mode: 0o600 });
    try {
        const bin = process.env.ULB_BIN ?? join(root, 'target/debug/ulb-better-erp');
        execFileSync(bin, ['user:create', email, 'Rita Anfrage', '--kind', 'staff', '--password-file', file], {
            cwd: root,
            stdio: 'pipe',
        });
    } finally {
        rmSync(file, { force: true });
    }
    const context = await browser.newContext({ storageState: undefined, baseURL });
    const page = await context.newPage();
    await page.goto('/login');
    await page.getByLabel('E-Mail-Adresse').fill(email);
    await page.getByLabel('Passwort').fill(password);
    await page.getByRole('button', { name: 'Anmelden' }).click();
    await expect(page).not.toHaveURL(/\/login$/);
    return page;
}

/** The id of the own space, its desk open under deskName(). */
async function openDesk(page: Page): Promise<number> {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN');
    const response = await page.request.put(`/api/spaces/${space!.id}/tickets/desk`, {
        data: { name: deskName(own), open: true },
        headers: token ? { 'x-xsrf-token': decodeURIComponent(token.value) } : {},
    });
    expect(response.ok(), await response.text()).toBe(true);
    return space!.id;
}

/** Writes a request to the own desk in the portal of `page`; returns the ticket's path. */
async function writeRequest(page: Page, subject: string): Promise<string> {
    await page.goto('/tickets');
    await page.getByRole('switch', { name: `Anfrage an ${deskName(own)} schreiben` }).click();
    await page.getByRole('textbox', { name: 'Betreff' }).fill(subject);
    await page.getByRole('textbox', { name: 'Ihr Anliegen' }).fill('Der Scanner im Lesesaal scannt nicht.');
    await page.getByRole('button', { name: 'Anfrage senden' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toContainText(subject);
    return new URL(page.url()).pathname;
}

test('the team answers with a text block, writes a note and sets status and deadline @TKT-05.1:807d', async ({
    page,
    browser,
    baseURL,
}) => {
    const spaceId = await openDesk(page);
    const title = unique('Eingang');

    // A text block with placeholders, kept on the space's page.
    await page.goto(`/tickets/spaces/${spaceId}`);
    await page.getByRole('link', { name: 'Textbausteine verwalten' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Textbausteine – ${own}`);
    const form = page.getByRole('region', { name: 'Neuer Textbaustein' });
    await form.getByRole('textbox', { name: 'Titel' }).fill(title);
    await form.getByRole('textbox', { name: 'Text' }).fill('Hallo {{requester}}, {{desk}} hat {{ticket}} erhalten.');
    await form.getByRole('button', { name: 'Textbaustein anlegen' }).click();
    await expect(page.getByRole('list', { name: 'Textbausteine' }).getByRole('heading', { name: title })).toBeVisible();

    // The requester writes; the team inserts the block filled in, and writes a note.
    const rita = await requester(browser, baseURL);
    const subject = unique('Scanner');
    const ticketPath = await writeRequest(rita, subject);
    const ref = `TK-${ticketPath.split('/').pop()}`;
    await page.goto(ticketPath);
    await page.getByRole('button', { name: `Textbaustein „${title}“ einfügen` }).click();
    const answer = page.getByRole('textbox', { name: 'Antwort' });
    await expect(answer).toHaveValue(`Hallo Rita Anfrage, ${deskName(own)} hat ${ref} erhalten.`);
    await page.getByRole('button', { name: 'Antwort senden' }).click();
    // In the entries, not the answer field: the field still shows the text until the send returns (#332).
    const entries = page.getByRole('list', { name: ref });
    await expect(entries.getByText(`${deskName(own)} hat ${ref} erhalten.`)).toBeVisible();
    const note = unique('Nur intern: Gerät ist alt');
    await page.getByRole('switch', { name: 'Als interne Notiz schreiben' }).click();
    await page.getByRole('textbox', { name: 'Interne Notiz' }).fill(note);
    await page.getByRole('button', { name: 'Notiz speichern' }).click();
    await expect(entries.getByText(note)).toBeVisible();

    // Status and a deadline by hand.
    await page.getByRole('switch', { name: 'Status auf „wartet“ setzen' }).click();
    await expect(page.getByRole('switch', { name: 'Status auf „wartet“ setzen' })).toHaveAttribute(
        'aria-checked',
        'true',
    );
    // Thirty days ahead at 10:00 in the browser's time zone; a deadline lies at most 366 days after the ticket.
    const due = new Date(Date.now() + 30 * 86_400_000);
    due.setHours(10, 0, 0, 0);
    const two = (n: number) => n.toString().padStart(2, '0');
    const local = `${two(due.getDate())}.${two(due.getMonth() + 1)}.${due.getFullYear()} 10:00`;
    await page.getByRole('textbox', { name: /Frist von Hand/ }).fill(local);
    await page.getByRole('button', { name: 'Frist speichern' }).click();
    await expect(page.getByText(`Frist ${due.toLocaleString('de-DE')} (von Hand)`)).toBeVisible();

    // The requester reads the answer and the status, never the note or the deadline.
    await rita.goto(ticketPath);
    await expect(rita.getByText(`${deskName(own)} hat ${ref} erhalten.`)).toBeVisible();
    await expect(rita.getByText('Status: wartet')).toBeVisible();
    await expect(rita.getByText(note)).toHaveCount(0);
    await expect(rita.getByText(/Frist/)).toHaveCount(0);
    await expect(rita.getByRole('switch', { name: 'Als interne Notiz schreiben' })).toHaveCount(0);
    await rita.context().close();
});

test('an unknown placeholder is refused with a message', async ({ page }) => {
    const spaceId = await openDesk(page);
    await page.goto(`/ticket-text-blocks/${spaceId}`);
    const form = page.getByRole('region', { name: 'Neuer Textbaustein' });
    await form.getByRole('textbox', { name: 'Titel' }).fill(unique('Kaputt'));
    await form.getByRole('textbox', { name: 'Text' }).fill('Gruß, {{agent}}');
    await form.getByRole('button', { name: 'Textbaustein anlegen' }).click();
    await expect(page.getByRole('alert')).toContainText('Den Platzhalter {{agent}} gibt es nicht.');
});

test('text blocks and the team view of a ticket pass axe', async ({ page }) => {
    const spaceId = await openDesk(page);
    await page.goto(`/ticket-text-blocks/${spaceId}`);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    const ticketPath = await writeRequest(page, unique('Axe'));
    await page.goto(ticketPath);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

test('the team keeps a checklist on a ticket that the requester never sees @WI-07.2:b16b', async ({
    page,
    browser,
    baseURL,
}) => {
    await openDesk(page);
    const rita = await requester(browser, baseURL);
    const ticketPath = await writeRequest(rita, unique('Checkliste'));
    await page.goto(ticketPath);
    const checklist = page.getByRole('main').getByRole('region', { name: 'Checkliste' });
    const text = unique('Zugang prüfen');
    await checklist.getByRole('textbox', { name: 'Neuer Eintrag' }).fill(text);
    await checklist.getByRole('button', { name: 'Hinzufügen' }).click();
    const box = checklist.getByRole('checkbox', { name: text });
    await expect(box).not.toBeChecked();
    await box.check();
    await expect(box).toBeChecked();
    await expect(checklist.getByText('1 von 1 erledigt')).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await rita.goto(ticketPath);
    await expect(rita.getByRole('heading', { level: 1 })).toBeVisible();
    await expect(rita.getByRole('region', { name: 'Checkliste' })).toHaveCount(0);
    await expect(rita.getByText(text)).toHaveCount(0);
    await rita.context().close();
});
