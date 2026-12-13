import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #45 a user can see: the approval panel right of the document names, per role,
// its RACI part and the state of each person the viewer may see. Rules, the four-eyes rule, DACI, persons
// (RCH-02) and REST/MCP parity are tested in tests/approvals.rs and tests/approval_doors.rs.

test('the approval panel shows the RACI parts and who approved', async ({ browser, baseURL }) => {
    // The demo: tickets on RACI, Leitung approves (A) and is informed in Katalogdienste (I); the lead of
    // Abteilung 1.1 approved the ticket "Titel doppelt im Katalog".
    cli(['demo:seed', '--only', 'approvals']);
    const account = newAccount('Freigaben');
    cli(['org:join', account.email, 'Abteilung 1.1']);
    const page = await signIn(browser, baseURL, account);
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === 'Katalogdienste');
    expect(space).toBeDefined();
    const listed = (await (await page.request.get(`/api/spaces/${space?.id}/tickets`)).json()) as {
        tickets: { id: number; subject: string }[];
    };
    const ticket = listed.tickets.find((entry) => entry.subject === 'Titel doppelt im Katalog');
    expect(ticket).toBeDefined();

    await page.goto(`/workflows/documents/TK-${ticket?.id}`);
    const panel = page.getByRole('complementary', { name: 'Freigaben' });
    await expect(panel).toContainText('Methode RACI');
    await expect(panel).toContainText('freigegeben');
    await expect(panel).toContainText('A · Rechenschaftspflichtig: Leitung');
    await expect(panel).toContainText('I · Informiert: Leitung');
    await expect(panel.getByRole('list', { name: 'Leitung' }).first()).toContainText('Anna Weber: hat freigegeben');
    // Nothing is left for this viewer to approve.
    await expect(panel.getByRole('button', { name: 'Freigeben' })).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
