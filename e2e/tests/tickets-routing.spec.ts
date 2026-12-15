import AxeBuilder from '@axe-core/playwright';
import { type Browser, type Page } from '@playwright/test';

import { newAccount, signIn } from './accounts';

import { account } from './account';
import { cli } from './cli';
import { deskName, OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #52 a user can see: the team pulls the next ticket from its queue, a person
// takes a ticket and gives it back, the department head pushes it to another team. Rights, concurrency, the
// suggestion slot and REST/MCP parity are tested in tests/ticket_routing.rs.

const own = OWN_SPACE;

test.beforeAll(() => {
    // Member of Team 1.1.1 and head of the department above both teams (role "Leitung": `tickets.route`).
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    cli(['org:join', account().email, 'Abteilung 1.1', '--manages']);
});

function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

async function spaceId(page: Page, name: string): Promise<number> {
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === name);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    return space!.id;
}

/** Headers for a write over REST with the session's XSRF token. */
async function writeHeaders(page: Page): Promise<Record<string, string>> {
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN')?.value ?? '';
    return { 'x-xsrf-token': decodeURIComponent(token), accept: 'application/json' };
}

/**
 * A second team of the department with its space, one per project, made by the head over REST (role
 * "Leitung" on the department). Not a seeded team: the load test of the CI claims the space of Team 1.1.2.
 */
async function otherTeamSpace(page: Page): Promise<string> {
    const name = `Raum Verteilung ${test.info().project.name}`;
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { name: string }[];
    if (spaces.some((space) => space.name === name)) return name;
    await page.goto('/tickets');
    const headers = await writeHeaders(page);
    const kinds = (await (await page.request.get('/api/org/kinds')).json()) as { id: number; key: string }[];
    const units = (await (await page.request.get('/api/org/units')).json()) as { id: number; name: string }[];
    const team = await page.request.post('/api/org/units', {
        headers,
        data: {
            parent_id: units.find((unit) => unit.name === 'Abteilung 1.1')!.id,
            kind_id: kinds.find((kind) => kind.key === 'team')!.id,
            name: `Team Verteilung ${test.info().project.name}`,
        },
    });
    expect(team.status(), await team.text()).toBe(201);
    const space = await page.request.post('/api/spaces', {
        headers,
        data: { team_id: ((await team.json()) as { id: number }).id, name },
    });
    expect(space.status(), await space.text()).toBe(201);
    return name;
}

/**
 * Opens the desk of `name` as the team and writes a request to it as another person, over REST; returns the
 * ticket's id. A team member who asks their own desk stays its requester and does not distribute it (#49).
 */
async function request(page: Page, requester: Page, name: string, subject: string): Promise<number> {
    const id = await spaceId(page, name);
    await page.goto('/tickets');
    const desk = await page.request.put(`/api/spaces/${id}/tickets/desk`, {
        headers: await writeHeaders(page),
        data: { name: deskName(name), open: true },
    });
    expect(desk.status(), await desk.text()).toBe(200);
    const deskId = ((await desk.json()) as { id: number }).id;
    const created = await requester.request.post(`/api/ticket-desks/${deskId}/tickets`, {
        headers: await writeHeaders(requester),
        data: { subject, body: 'Bitte verteilen.' },
    });
    expect(created.status(), await created.text()).toBe(201);
    return ((await created.json()) as { id: number }).id;
}

/** A person outside the teams who writes the requests. */
async function requester(browser: Browser, baseURL: string | undefined): Promise<Page> {
    const page = await signIn(browser, baseURL, newAccount('Anfrage'));
    await page.goto('/tickets');
    return page;
}

// req: TKT-10.3
test('a person takes a ticket, gives it back, and the department head pushes it to another team', async ({
    page,
    browser,
    baseURL,
}) => {
    const other = await otherTeamSpace(page);
    const subject = unique('Verteilen');
    const id = await request(page, await requester(browser, baseURL), own, subject);
    await page.goto(`/tickets/${id}`);
    const panel = page.getByRole('region', { name: 'Verteilung' });
    await expect(panel.getByText('Noch niemand bearbeitet dieses Ticket.')).toBeVisible();

    await panel.getByRole('button', { name: 'Ticket übernehmen' }).click();
    await expect(panel.getByText('Sie bearbeiten dieses Ticket.')).toBeVisible();
    await panel.getByRole('button', { name: 'Ticket zurückgeben' }).click();
    await expect(panel.getByText('Noch niemand bearbeitet dieses Ticket.')).toBeVisible();

    await panel.getByRole('button', { name: `An ${other} weiterleiten` }).click();
    await expect(panel.getByRole('status')).toHaveText(`Das Ticket liegt jetzt bei ${other}.`);
    // Now in the other team's queue.
    await page.goto(`/tickets/spaces/${await spaceId(page, other)}`);
    await expect(page.getByText(subject)).toBeVisible();
});

// req: TKT-10.1
test('the team pulls the next free ticket from its queue', async ({ page, browser, baseURL }) => {
    await request(page, await requester(browser, baseURL), own, unique('Ziehen'));
    await page.goto(`/tickets/spaces/${await spaceId(page, own)}`);
    await page.getByRole('button', { name: 'Nächstes Ticket ziehen' }).click();
    // The oldest free ticket opens, assigned to the caller (another project may have pulled this one).
    await expect(
        page.getByRole('region', { name: 'Verteilung' }).getByText('Sie bearbeiten dieses Ticket.'),
    ).toBeVisible();
});

test('the ticket page with its distribution panel passes axe', async ({ page, browser, baseURL }) => {
    const id = await request(page, await requester(browser, baseURL), own, unique('Axe'));
    await page.goto(`/tickets/${id}`);
    await expect(page.getByRole('button', { name: 'Ticket übernehmen' })).toBeVisible();
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
});
