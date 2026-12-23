import AxeBuilder from '@axe-core/playwright';
import { randomBytes } from 'node:crypto';

import { type Page } from '@playwright/test';

import { account } from './account';
import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// SLC-09.10 and SLC-09.11 (issue 709) as a user sees them: the product owner of a new draft asks a colleague; the
// colleague sees the question with its deadline on the portal and answers; the answer shows on the draft's page.
// Who may ask whom, the deadline, the limits and the 404 for anyone else are tested in tests/service_feedback.rs.

const colleagueName = `Rueckmeldung${randomBytes(3).toString('hex')}`;
let colleague: { email: string; password: string };

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'service-catalog']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    colleague = newAccount(colleagueName);
    cli(['org:join', colleague.email, 'Team 1.1.1']);
});

/** A new draft of the e2e account, who becomes its product owner, with a question to the colleague. */
async function ask(page: Page, question: string) {
    const name = `Feedback-Dienst ${test.info().project.name}-${Date.now()}`;
    await page.goto('/services');
    const create = page.getByRole('form', { name: 'Neuer Serviceentwurf' });
    await create.getByLabel('Bezeichnung').fill(name);
    await create.getByLabel('Servicebeschreibung (kurz)').fill('Rückmeldungen einholen.');
    await create.getByRole('button', { name: 'Entwurf anlegen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);

    const feedback = page.getByRole('region', { name: 'Rückmeldungen' });
    await expect(feedback.getByText('Noch keine Frage gestellt.')).toBeVisible();
    await feedback.getByLabel('Frage').fill(question);
    await feedback.getByLabel('Antwort bis (JJJJ-MM-TT)').fill('2099-01-01');
    await expect(feedback.getByRole('button', { name: 'Frage stellen' })).toBeVisible();
    // A deadline more than a year ahead is refused with a reason.
    await feedback.getByLabel(colleagueName, { exact: true }).check();
    await feedback.getByRole('button', { name: 'Frage stellen' }).click();
    await expect(feedback.getByRole('alert')).toContainText('mehr als ein Jahr');
    await feedback.getByLabel('Antwort bis (JJJJ-MM-TT)').fill(soon());
    await feedback.getByRole('button', { name: 'Frage stellen' }).click();
    await expect(feedback.getByRole('list', { name: 'Rückmeldungen' })).toContainText(question);
    await expect(feedback).toContainText('0 von 1 haben geantwortet.');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    return { name, url: page.url() };
}

/** Ten days ahead, `YYYY-MM-DD`. */
function soon(): string {
    const day = new Date(Date.now() + 10 * 24 * 3600 * 1000);
    return day.toISOString().slice(0, 10);
}

/** `TT.MM.JJJJ` of `soon()`. */
function soonGerman(): string {
    const [year, month, day] = soon().split('-');
    return `${day}.${month}.${year}`;
}

test('the asked colleague sees the question with its deadline on the portal @SLC-09.10:a0c8', async ({
    page,
    browser,
    baseURL,
}) => {
    const question = `Passt der Ablauf? ${Date.now()}`;
    const draft = await ask(page, question);

    const other = await signIn(browser, baseURL, colleague);
    await other.goto('/portal');
    const questions = other.getByRole('region', { name: 'Fragen zu Diensten an Sie' });
    const item = questions.getByRole('listitem').filter({ hasText: question });
    await expect(item).toContainText(`${draft.name}, Antwort bis ${soonGerman()}`);
    await expect(item.getByRole('button', { name: 'Antwort senden' })).toBeVisible();
    expect((await new AxeBuilder({ page: other }).analyze()).violations).toEqual([]);
    await other.context().close();
});

test('the answer shows on the draft for its editors @SLC-09.11:7655', async ({ page, browser, baseURL }) => {
    const question = `Wer nutzt den Dienst? ${Date.now()}`;
    const draft = await ask(page, question);

    const other = await signIn(browser, baseURL, colleague);
    await other.goto('/portal');
    const item = other
        .getByRole('region', { name: 'Fragen zu Diensten an Sie' })
        .getByRole('listitem')
        .filter({ hasText: question });
    await item.getByLabel('Ihre Antwort').fill('Unser Team, ab Januar.');
    await item.getByRole('button', { name: 'Antwort senden' }).click();
    await expect(other.getByRole('status')).toContainText('Danke, Ihre Antwort ist gespeichert.');
    await expect(item).toContainText('Ihre Antwort: Unser Team, ab Januar.');
    // The colleague does not read the draft's answers.
    await other.goto(draft.url);
    await expect(other.getByRole('region', { name: 'Rückmeldungen' })).toHaveCount(0);
    await other.context().close();

    await page.goto(draft.url);
    const feedback = page.getByRole('region', { name: 'Rückmeldungen' });
    await expect(feedback).toContainText(`${colleagueName}: Unser Team, ab Januar.`);
    await expect(feedback).toContainText('1 von 1 haben geantwortet.');
});
