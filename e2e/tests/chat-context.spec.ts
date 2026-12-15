import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';

import { newAccount, signIn } from './accounts';
import { account } from './account';
import { cli } from './cli';
import { deskName, OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #31 a user can see (CHT-04, CHT-05): on an artifact's page the chat
// column switches between the artifact's thread and the space chat and prefills the reference
// (switchable); `/` actions, `#` references and `@` mentions in the input; the mentioned person sees
// the mention and marks it read. Rights and the server's checks are tested in tests/chat_mentions.rs.

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

async function ownSpace(page: Page): Promise<number> {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as {
        id: number;
        name: string;
    }[];
    const space = spaces.find((entry) => entry.name === OWN_SPACE);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    return space!.id;
}

function column(page: Page) {
    return page.getByRole('complementary', { name: 'Chat' });
}

async function expand(page: Page) {
    const button = column(page).getByRole('button', { name: 'Chat ausklappen' });
    if (await button.isVisible()) await button.click();
}

/** A ticket of the own space, written in the portal; its artifact ID. */
async function ticket(page: Page): Promise<string> {
    const spaceId = await ownSpace(page);
    await page.goto(`/tickets/spaces/${spaceId}`);
    await page.getByRole('textbox', { name: 'Name für Anfragende' }).fill(deskName(OWN_SPACE));
    const open = page.getByRole('switch', { name: 'Nimmt Anfragen an' });
    if ((await open.getAttribute('aria-checked')) !== 'true') await open.click();
    await page.getByRole('button', { name: 'Anlaufstelle speichern' }).click();
    await expect(page.getByText(`Die Anlaufstelle „${deskName(OWN_SPACE)}“ nimmt Anfragen an.`)).toBeVisible();
    await page.goto('/tickets');
    await page
        .getByRole('switch', {
            name: `Anfrage an ${deskName(OWN_SPACE)} schreiben`,
        })
        .click();
    await page.getByRole('textbox', { name: 'Betreff' }).fill(unique('Chat-Bezug'));
    await page.getByRole('textbox', { name: 'Ihr Anliegen' }).fill('Bitte im Chat besprechen.');
    await page.getByRole('button', { name: 'Anfrage senden' }).click();
    await expect(page).toHaveURL(/\/tickets\/\d+$/);
    return `TK-${new URL(page.url()).pathname.split('/').pop()}`;
}

// req: CHT-04.1, CHT-04.2, CHT-05.2
test("an artifact's page shows its thread, switches to the space chat and prefills the reference", async ({ page }) => {
    const artifact = await ticket(page);
    await page.goto(`/references/${artifact}`);
    await expand(page);
    const chat = column(page);
    const space = chat.getByRole('button', { name: 'Raum-Chat' });
    const thread = chat.getByRole('button', {
        name: `Thread ${artifact}`,
        exact: true,
    });
    await expect(thread).toHaveAttribute('aria-pressed', 'true');
    await expect(chat.getByRole('textbox', { name: `Antwort im Thread ${artifact}` })).toBeVisible();

    await space.click();
    await expect(space).toHaveAttribute('aria-pressed', 'true');
    const input = chat.getByRole('textbox', { name: 'Nachricht' });
    await expect(input).toHaveValue(`${artifact} `);
    // Switched off, the input starts empty, also after a reload.
    const prefill = chat.getByRole('switch', {
        name: `Bezug ${artifact} ins Eingabefeld`,
    });
    await expect(prefill).toHaveAttribute('aria-checked', 'true');
    await prefill.click();
    await expect(input).toHaveValue('');
    await page.reload();
    await expand(page);
    await column(page).getByRole('button', { name: 'Raum-Chat' }).click();
    await expect(column(page).getByRole('textbox', { name: 'Nachricht' })).toHaveValue('');
    await column(page)
        .getByRole('switch', { name: `Bezug ${artifact} ins Eingabefeld` })
        .click();
    await expect(column(page).getByRole('textbox', { name: 'Nachricht' })).toHaveValue(`${artifact} `);

    // `#` offers the shown artifact; `/thread` opens its thread again (a new chat on it).
    const field = column(page).getByRole('textbox', { name: 'Nachricht' });
    await field.fill('siehe #tk');
    await column(page).getByRole('list', { name: 'Vorschläge' }).getByRole('button', { name: artifact }).click();
    await expect(field).toHaveValue(`siehe ${artifact} `);
    await field.fill('/thread');
    await field.press('Enter');
    await expect(
        column(page).getByRole('textbox', {
            name: `Antwort im Thread ${artifact}`,
        }),
    ).toBeVisible();

    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
});

// req: CHT-05.1
test('slash actions open the space chat, a thread and the help', async ({ page }) => {
    const spaceId = await ownSpace(page);
    await page.goto(`/chat/spaces/${spaceId}`);
    await expand(page);
    const chat = column(page);
    const units = (await (await page.request.get('/api/org/units')).json()) as {
        id: number;
        name: string;
    }[];
    const team = units.find((unit) => unit.name === 'Team 1.1.1');
    const artifact = `ORG-${team!.id}`;

    await chat.getByRole('textbox', { name: 'Nachricht' }).fill('/hilfe');
    await chat.getByRole('button', { name: 'Senden' }).click();
    await expect(chat.getByText('Aktionen im Eingabefeld:')).toBeVisible();
    await chat.getByRole('textbox', { name: 'Nachricht' }).fill(`/thread ${artifact.toLowerCase()}`);
    await chat.getByRole('button', { name: 'Senden' }).click();
    await expect(chat.getByRole('textbox', { name: `Antwort im Thread ${artifact}` })).toBeVisible();
    await chat.getByRole('textbox', { name: `Antwort im Thread ${artifact}` }).fill('/gibtsnicht');
    await chat.getByRole('button', { name: 'Senden' }).click();
    await expect(chat.getByText('Die Aktion /gibtsnicht gibt es nicht. /hilfe zeigt alle.')).toBeVisible();
    await chat.getByRole('textbox', { name: `Antwort im Thread ${artifact}` }).fill('/raum');
    await chat.getByRole('button', { name: 'Senden' }).click();
    await expect(chat.getByRole('textbox', { name: 'Nachricht' })).toBeVisible();
});

// req: CHT-05.3
test('a mentioned team member sees the mention and marks it read', async ({ page, browser, baseURL }) => {
    const name = `Grete${Date.now().toString(36)}`;
    const other = newAccount(name);
    cli(['org:join', other.email, 'Team 1.1.1']);
    const spaceId = await ownSpace(page);
    await page.goto(`/chat/spaces/${spaceId}`);
    await expand(page);
    const chat = column(page);
    const field = chat.getByRole('textbox', { name: 'Nachricht' });
    await field.fill(`Kannst du helfen, @${name.slice(0, -1)}`);
    await chat
        .getByRole('list', { name: 'Vorschläge' })
        .getByRole('button', { name: `@${name}` })
        .click();
    await expect(field).toHaveValue(`Kannst du helfen, @${name} `);
    await field.press('End');
    await field.pressSequentially('bitte?');
    await chat.getByRole('button', { name: 'Senden' }).click();
    const text = `Kannst du helfen, @${name} bitte?`;
    await expect(chat.getByRole('list', { name: 'Chat' }).getByText(text)).toBeVisible();

    const grete = await signIn(browser, baseURL, other);
    await grete.goto(`/chat/spaces/${spaceId}`);
    await expand(grete);
    const mentions = column(grete).getByRole('button', {
        name: '1 neue Erwähnungen',
    });
    await mentions.click();
    const list = column(grete).getByRole('list', { name: 'Erwähnungen' });
    await expect(list.getByText(text)).toBeVisible();
    await list.getByRole('button', { name: 'Als gelesen markieren' }).click();
    await expect(column(grete).getByRole('button', { name: 'Erwähnungen', exact: true })).toBeVisible();
    await grete.context().close();
});
