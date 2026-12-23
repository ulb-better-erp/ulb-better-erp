import { execFileSync } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import AxeBuilder from '@axe-core/playwright';
import { type Page } from '@playwright/test';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #11 (WI-03, UX-05) a user can see: an ID in a
// text is a badge, a click opens the short info, "Groß öffnen" changes the
// page, a link shows on both sides. Organisation units are the first type.

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');

interface Unit {
    id: number;
    name: string;
    parent_id: number | null;
}

test.beforeAll(() => {
    // The demo organisation; the seeder does nothing when it exists already.
    const bin = process.env.ULB_BIN ?? join(root, 'target/debug/ulb-better-erp');
    execFileSync(bin, ['db:seed', 'organisation'], { cwd: root, stdio: 'pipe' });
});

async function unit(page: Page, name: string): Promise<Unit> {
    const response = await page.request.get('/api/org/units', { headers: { accept: 'application/json' } });
    expect(response.ok()).toBe(true);
    const found = ((await response.json()) as Unit[]).find((candidate) => candidate.name === name);
    expect(found, `unit ${name} is seeded`).toBeDefined();
    return found!;
}

const ref = (unit: Unit) => `ORG-${unit.id}`;

async function expectAccessible(page: Page) {
    const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
    expect(results.violations).toEqual([]);
}

test('an ID in a text is a badge with short info, and "Groß öffnen" changes the page @WI-03.2:e907', async ({
    page,
}) => {
    const team = await unit(page, 'Team A.1');
    const institute = await unit(page, 'Institut A');
    await page.goto(`/references/${ref(team)}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`${ref(team)} Team A.1`);

    const badge = page.getByRole('button', { name: `Kurzinfo zu ${ref(institute)} öffnen` });
    await expect(badge).toHaveText(ref(institute));
    await badge.click();
    const dialog = page.getByRole('dialog', { name: `${ref(institute)} Institut A` });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText('Organisationseinheit');
    await expect(dialog).toContainText('Vertraulichkeitsklasse V2');
    await expectAccessible(page);

    await dialog.getByRole('button', { name: 'Schließen' }).click();
    await expect(dialog).toBeHidden();
    await badge.click();
    await dialog.getByRole('link', { name: 'Groß öffnen' }).click();
    await expect(page).toHaveURL(new RegExp(`/references/${ref(institute)}$`));
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(`${ref(institute)} Institut A`);
});

test('an unknown ID has no page, like a hidden one', async ({ page }) => {
    const response = await page.goto('/references/ORG-999999999');
    expect(response?.status()).toBe(404);
});

test('a link shows on both sides and can be removed @UX-05.1:59b2', async ({ page }, testInfo) => {
    // Each project links its own pair, so desktop and phone can run at once.
    const [one, other] =
        testInfo.project.name === 'phone'
            ? [await unit(page, 'Team 1.1.1'), await unit(page, 'Team 1.1.2')]
            : [await unit(page, 'Institut A'), await unit(page, 'Institut B')];
    const links = page.getByRole('list', { name: 'Verknüpfungen' });
    const field = page.getByLabel('Mit Eintrag verknüpfen (Nummer wie WI-405)');

    await page.goto(`/references/${ref(one)}`);
    await field.fill('ORG-999999999');
    await page.getByRole('button', { name: 'Verknüpfen' }).click();
    await expect(page.getByRole('alert')).toHaveText('Kein sichtbarer Eintrag mit dieser Nummer.');

    await field.fill(ref(other));
    await page.getByRole('button', { name: 'Verknüpfen' }).click();
    await expect(links.getByRole('button', { name: `Kurzinfo zu ${ref(other)} öffnen` })).toBeVisible();
    await expect(field).toHaveValue('');
    await expectAccessible(page);

    await page.goto(`/references/${ref(other)}`);
    await expect(links.getByRole('button', { name: `Kurzinfo zu ${ref(one)} öffnen` })).toBeVisible();
    await page.getByRole('button', { name: `Verknüpfung mit ${ref(one)} entfernen` }).click();
    await expect(page.getByText('Noch keine Verknüpfungen.')).toBeVisible();

    await page.goto(`/references/${ref(one)}`);
    await expect(page.getByText('Noch keine Verknüpfungen.')).toBeVisible();
});
