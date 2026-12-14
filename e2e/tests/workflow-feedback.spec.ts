import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criterion of issue #39 a user can see in the editor: a transition gets a feedback text to the
// requesters, which the preview names. Delivery to the requester (answer and mail, manual and automatic
// transitions) is tested in tests/workflow_feedback.rs.

// req: TKT-06.1
test('a transition gets a feedback text to the requesters', async ({ browser, baseURL }) => {
    const account = newAccount('Rueckmeldung');
    cli(['db:seed', 'organisation', '--force']);
    cli(['roles:bootstrap', account.email]);
    const page = await signIn(browser, baseURL, account);
    const suffix = `${test
        .info()
        .project.name.replace(/[^a-z0-9]/gi, '')
        .toLowerCase()}${Date.now().toString(36)}`;
    await page.goto('/workflows');
    await page.getByLabel('Schlüssel (a-z, 0-9, _ und .)').fill(`fb_${suffix}`);
    await page.getByLabel('Name', { exact: true }).fill(`Rückmeldung ${suffix}`);
    await page.getByRole('button', { name: 'Anlegen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Rückmeldung ${suffix}`);

    const editor = page.getByLabel('Definition in Textform');
    const text = await editor.inputValue();
    const feedback =
        '"post_functions": [{ "type": "feedback", "message": "Ihre Anfrage {{artifact}} ist {{state}}." }]';
    await editor.fill(text.replace('"post_functions": []', feedback));
    await page.getByRole('button', { name: 'Als neue Version speichern' }).click();
    await expect(page.getByRole('link', { name: 'Version 2 ansehen' })).toHaveAttribute('aria-current', 'true');
    await expect(page.getByText('Rückmeldung an Anfragende: „Ihre Anfrage {{artifact}} ist {{state}}.“')).toBeVisible();

    // An unknown placeholder is refused with the server's reason.
    await editor.fill(text.replace('"post_functions": []', feedback.replace('{{state}}', '{{assignee}}')));
    await page.getByRole('button', { name: 'Als neue Version speichern' }).click();
    await expect(page.getByRole('alert')).toContainText('feedback text');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
