import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criterion CHT-09.2 a user can see: a private conversation with the agent, reachable from the
// chat column and the chat app. Only its owner reads it; the agent answers when it is switched on, so the
// test looks at the person's own message and at the conversation staying private to the API of the person.

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

test('the chat app reaches the private conversation with the agent and keeps what was written @CHT-09.2:5eff', async ({
    page,
}) => {
    await page.goto('/chat-app/start');
    await page.getByRole('button', { name: 'Agent' }).click();
    await expect(page.getByRole('heading', { name: 'Gespräch mit dem Agenten' })).toBeVisible();
    const text = `Frage ${test.info().project.name} ${Date.now().toString(36)}`;
    await page.getByRole('textbox', { name: 'Nachricht an den Agenten' }).fill(text);
    await page.getByRole('button', { name: 'Senden' }).click();
    await expect(page.getByRole('list', { name: 'Gespräch mit dem Agenten' }).getByText(text)).toBeVisible();
    // Back to the space chat and again: the conversation is stored, not only shown.
    await page.getByRole('button', { name: 'Raumchat' }).click();
    await page.getByRole('button', { name: 'Agent' }).click();
    await expect(page.getByText(text)).toBeVisible();
    const shown = (await (await page.request.get('/api/ai-agent/conversation')).json()) as {
        messages: { body: string; from_agent: boolean }[];
    };
    expect(shown.messages.some((message) => message.body === text && !message.from_agent)).toBe(true);
});

test('the conversation can be deleted after a confirmation @CHT-09.2:5eff', async ({ page }) => {
    await page.goto('/chat-app/start');
    await page.getByRole('button', { name: 'Agent' }).click();
    await page.getByRole('textbox', { name: 'Nachricht an den Agenten' }).fill('Zum Löschen');
    await page.getByRole('button', { name: 'Senden' }).click();
    await expect(page.getByText('Zum Löschen')).toBeVisible();
    await page.getByRole('button', { name: 'Gespräch löschen' }).click();
    await page.getByRole('button', { name: 'Gespräch endgültig löschen' }).click();
    await expect(page.getByText('Noch keine Nachrichten. Fragen Sie den Agenten etwas.')).toBeVisible();
});
