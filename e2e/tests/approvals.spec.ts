import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #45 a user can see: the approval panel right of the document names, per role,
// its RACI part and the state of each person the viewer may see. Rules, the four-eyes rule, DACI, persons
// (RCH-02) and REST/MCP parity are tested in tests/approvals.rs and tests/approval_doors.rs.

// req: ANF-06.1, ANF-08.1
test('the approval panel shows the RACI parts and who approved', async ({ browser, baseURL }) => {
    // The demo: tickets on RACI, Leitung approves (A) and is informed in Katalogdienste (I); the lead of
    // Abteilung 1.1 approved the ticket "Titel doppelt im Katalog".
    cli(['demo:seed', '--only', 'approvals']);
    const account = newAccount('Freigaben');
    cli(['org:join', account.email, 'Abteilung 1.1']);
    const page = await signIn(browser, baseURL, account);
    // The demo space of Team 1.1.1 is whatever space that team has (here the shared "Raum Team 1.1.1"),
    // so the ticket is looked up in every space the viewer sees.
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number }[];
    let ticket: { id: number; subject: string } | undefined;
    for (const space of spaces) {
        const response = await page.request.get(`/api/spaces/${space.id}/tickets`);
        if (!response.ok()) continue;
        const listed = (await response.json()) as { tickets: { id: number; subject: string }[] };
        ticket ??= listed.tickets.find((entry) => entry.subject === 'Titel doppelt im Katalog');
    }
    expect(ticket).toBeDefined();

    await page.goto(`/workflows/documents/TK-${ticket?.id}`);
    const panel = page.getByRole('complementary', { name: 'Freigaben' });
    // ANF-08: right of the document on a wide screen (the grid has two columns from 1024 px); a narrow
    // screen stacks the panel below the document instead.
    if ((page.viewportSize()?.width ?? 0) >= 1024) {
        const states = await page.getByRole('list', { name: 'Zustände' }).boundingBox();
        const aside = await panel.boundingBox();
        expect(states).not.toBeNull();
        expect(aside).not.toBeNull();
        expect(aside!.x).toBeGreaterThanOrEqual(states!.x + states!.width);
        expect(aside!.y).toBeLessThan(states!.y + states!.height);
    }
    await expect(panel).toContainText('Methode RACI');
    await expect(panel).toContainText('freigegeben');
    await expect(panel).toContainText('A · Rechenschaftspflichtig: Leitung');
    await expect(panel).toContainText('I · Informiert: Leitung');
    await expect(panel.getByRole('list', { name: 'Leitung' }).first()).toContainText('Anna Weber: hat freigegeben');
    // Nothing is left for this viewer to approve.
    await expect(panel.getByRole('button', { name: 'Freigeben' })).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
