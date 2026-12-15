import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #30 a user can see: a chat per space in the chat column, a thread
// per artifact shown as an expandable block, writing in the space chat and in a thread. Rights,
// switch and broadcast are tested in tests/chat.rs; the 1 s delivery needs the live server (Q14).

const own = 'Raum Team 1.1.1';

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

/** The unique text of one message in this run. */
function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

/** Opens the chat page of the own space and the chat column, returns the column and the space id. */
async function openChat(page: Page) {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    await page.goto(`/chat/spaces/${space!.id}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Chat – ${own}`);
    const column = page.getByRole('complementary', { name: 'Chat' });
    const expand = column.getByRole('button', { name: 'Chat ausklappen' });
    if (await expand.isVisible()) await expand.click();
    return { column, spaceId: space!.id };
}

async function xsrf(page: Page): Promise<string> {
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN')?.value ?? '';
    return decodeURIComponent(token);
}

// req: CHT-01.1
test('a message written in the chat column appears in the space chat', async ({ page }) => {
    const { column } = await openChat(page);
    const text = unique('Guten Morgen');
    await column.getByRole('textbox', { name: 'Nachricht' }).fill(text);
    await column.getByRole('button', { name: 'Senden' }).click();
    await expect(column.getByRole('list', { name: 'Chat' }).getByText(text)).toBeVisible();
    await expect(column.getByRole('textbox', { name: 'Nachricht' })).toHaveValue('');
    // Still there after a reload: stored, not only shown.
    await page.reload();
    await expect(page.getByRole('complementary', { name: 'Chat' }).getByText(text)).toBeVisible();
});

// req: CHT-03.2
test('a thread is one block that expands to its messages and takes a reply', async ({ page }) => {
    const { spaceId } = await openChat(page);
    const units = (await (await page.request.get('/api/org/units')).json()) as { id: number; name: string }[];
    const team = units.find((unit) => unit.name === 'Team 1.1.1');
    expect(team, JSON.stringify(units)).toBeDefined();
    const artifact = `ORG-${team!.id}`;
    const first = unique('Zum Team');
    for (const body of [first, unique('Noch etwas')]) {
        const response = await page.request.post(`/api/spaces/${spaceId}/chat/messages`, {
            data: { body, thread: artifact },
            headers: { 'X-XSRF-TOKEN': await xsrf(page), Accept: 'application/json' },
        });
        expect(response.status(), await response.text()).toBe(201);
    }

    await page.reload();
    const column = page.getByRole('complementary', { name: 'Chat' });
    // Other runs and the other project write in the same thread: the count is at least 2.
    const block = column.getByRole('button', { name: new RegExp(`^Thread ${artifact} · \\d+ Nachrichten$`) });
    await expect(block).toHaveAttribute('aria-expanded', 'false');
    await expect(column.getByText(first)).toHaveCount(0);
    await block.click();
    await expect(block).toHaveAttribute('aria-expanded', 'true');
    const thread = column.getByRole('list', { name: `Thread ${artifact}` });
    await expect(thread.getByText(first)).toBeVisible();

    const reply = unique('Antwort');
    const field = column.getByRole('textbox', { name: `Antwort im Thread ${artifact}` });
    await field.fill(reply);
    await field.press('Enter');
    await expect(thread.getByText(reply)).toBeVisible();
    await block.click();
    await expect(block).toHaveAttribute('aria-expanded', 'false');
    await expect(column.getByText(`: ${reply}`)).toBeVisible();
});

test('the chat column with a space chat has no accessibility violations', async ({ page }) => {
    const { column } = await openChat(page);
    await expect(column.getByRole('textbox', { name: 'Nachricht' })).toBeVisible();
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
});
