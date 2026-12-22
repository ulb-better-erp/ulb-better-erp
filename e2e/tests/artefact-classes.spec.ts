import { type Locator, type Page } from '@playwright/test';

import { account } from './account';
import { cli } from './cli';
import { deskName, OWN_SPACE } from './desks';
import { expect, test } from './fixtures';

// Confidentiality classes of artefacts a user can see (CLS-02.13, CLS-02.14): the page and every list row of a
// requirement, a ticket and a wiki page carry the class badge. Which class an artefact gets, who reads it and
// the doors are tested in tests/artifact_classes.rs and tests/artifact_classes_v3/.

const own = OWN_SPACE;

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
    // The same link as e2e/tests/wiki.spec.ts: the specs share the seeded team.
    cli(['gitlab:link', 'Team 1.1.1', '9002', '--path', 'ulb-demo/katalogdienste']);
});

function unique(what: string): string {
    return `${what} ${test.info().project.name} ${Date.now().toString(36)}`;
}

async function headers(page: Page): Promise<Record<string, string>> {
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN')?.value ?? '';
    return { 'x-xsrf-token': decodeURIComponent(token), accept: 'application/json' };
}

interface Made {
    requirement: { id: number; ref: string; title: string };
    ticket: { id: number; ref: string; subject: string };
    wiki: { space: number; id: number; title: string };
}

/** A requirement, a ticket and a wiki page in the own space, each of class V2 (the default), over REST. */
async function make(page: Page): Promise<Made> {
    await page.goto('/requirements');
    const spaces = (await (await page.request.get('/api/spaces')).json()) as { id: number; name: string }[];
    const space = spaces.find((entry) => entry.name === own);
    expect(space, JSON.stringify(spaces)).toBeDefined();
    const spaceId = space!.id;
    const title = unique('Klassenakte');
    const requirement = await page.request.post(`/api/spaces/${spaceId}/requirements`, {
        headers: await headers(page),
        data: { title, sections: [{ key: '1', heading: 'Ziel', text: 'Die Klasse ist sichtbar.' }] },
    });
    expect(requirement.status(), await requirement.text()).toBe(201);
    const desk = await page.request.put(`/api/spaces/${spaceId}/tickets/desk`, {
        headers: await headers(page),
        data: { name: deskName(own), open: true },
    });
    expect(desk.status(), await desk.text()).toBe(200);
    const subject = unique('Klassenfrage');
    const ticket = await page.request.post(`/api/ticket-desks/${((await desk.json()) as { id: number }).id}/tickets`, {
        headers: await headers(page),
        data: { subject, body: 'Welche Klasse?' },
    });
    expect(ticket.status(), await ticket.text()).toBe(201);
    const pageTitle = unique('Klassenseite');
    const wiki = await page.request.post(`/api/spaces/${spaceId}/wiki`, {
        headers: await headers(page),
        data: { title: pageTitle, content: 'Text.' },
    });
    expect(wiki.status(), await wiki.text()).toBe(201);
    const stored = (await requirement.json()) as { id: number; ref: string };
    const opened = (await ticket.json()) as { id: number; ref: string };
    return {
        requirement: { ...stored, title },
        ticket: { ...opened, subject },
        wiki: { space: spaceId, id: ((await wiki.json()) as { id: number }).id, title: pageTitle },
    };
}

const badge = 'Vertraulichkeitsklasse V2';

test('the page of a requirement, a ticket and a wiki page shows its class @CLS-02.13:ceb5', async ({ page }) => {
    const made = await make(page);
    await page.goto(`/requirements/${made.requirement.id}`);
    await expect(page.getByRole('heading', { level: 1 })).toContainText(made.requirement.title);
    await expect(page.getByRole('main').getByText(badge)).toHaveCount(1);
    await page.goto(`/tickets/${made.ticket.id}`);
    await expect(page.getByRole('heading', { level: 1 })).toContainText(made.ticket.subject);
    await expect(page.getByRole('main').getByText(badge)).toHaveCount(1);
    await page.goto(`/wiki/spaces/${made.wiki.space}?page=${made.wiki.id}`);
    await expect(page.getByRole('article', { name: made.wiki.title }).getByText(badge)).toHaveCount(1);
    // Beside the heading, not in it: the page keeps its title as its name.
    await expect(page.getByRole('heading', { level: 2, name: made.wiki.title, exact: true })).toBeVisible();
});

/** Every row of `list` carries a class badge, and the row naming `title` carries V2. */
async function everyRow(page: Page, list: Locator, title: string): Promise<void> {
    const row = list.getByRole('listitem').filter({ hasText: title });
    await expect(row.locator('[data-class="V2"]')).toHaveCount(1);
    await expect(row.locator('[data-class="V2"]')).toContainText(badge);
    await expect(list.getByRole('listitem').filter({ hasNot: page.locator('[data-class]') })).toHaveCount(0);
}

test('every row of the requirement, ticket, wiki and search lists shows its class @CLS-02.14:01f5', async ({
    page,
}) => {
    const made = await make(page);
    await page.goto('/requirements');
    await everyRow(page, page.getByRole('list', { name: 'Anforderungen Ihrer Räume' }), made.requirement.title);
    await page.goto('/tickets');
    await everyRow(page, page.getByRole('list', { name: 'Meine Anfragen' }), made.ticket.subject);
    await page.goto(`/tickets/spaces/${made.wiki.space}`);
    await everyRow(page, page.getByRole('list', { name: `Tickets – ${own}` }), made.ticket.subject);
    await page.goto(`/wiki/spaces/${made.wiki.space}?page=${made.wiki.id}`);
    await everyRow(page, page.getByRole('navigation', { name: 'Seiten' }).getByRole('list'), made.wiki.title);
    // The links of an artefact on its references page (the `Linked` panel: Linked.test.tsx).
    await page.goto(`/references/${made.ticket.ref}`);
    await page.getByLabel('Mit Eintrag verknüpfen (Nummer wie WI-405)').fill(made.requirement.ref);
    await page.getByRole('button', { name: 'Verknüpfen' }).click();
    await everyRow(page, page.getByRole('list', { name: 'Verknüpfungen' }), made.requirement.title);
    // The search page lists each found artefact with its class.
    for (const [group, title] of [
        ['Anforderungen', made.requirement.title],
        ['Anfragen', made.ticket.subject],
        ['Wiki-Seiten', made.wiki.title],
    ]) {
        await page.goto(`/search?q=${encodeURIComponent(title!)}`);
        await everyRow(page, page.getByRole('region', { name: group }).getByRole('list'), title!);
    }
});
