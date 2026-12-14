import AxeBuilder from '@axe-core/playwright';
import { type Locator, type Page } from '@playwright/test';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #15 (UX-01..06, WI-02, CHT-02), one test each.

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 0) < 768;

async function openNavigation(page: Page) {
    if (isPhone(page)) await page.getByRole('button', { name: 'Menü' }).click();
    return page.getByRole('navigation', { name: 'Hauptnavigation' });
}

async function box(locator: Locator) {
    const b = await locator.boundingBox();
    expect(b, 'element is laid out').not.toBeNull();
    return b!;
}

function overlap(a: { x: number; y: number; width: number; height: number }, b: typeof a) {
    return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

// req: UX-03.1
test('the search is in the top bar on every page, "Mir zugewiesen" is the first entry', async ({ page }) => {
    await page.goto('/');
    // The search needs no open menu, on a phone neither (DS-NAV-01).
    const search = page.getByRole('banner').getByRole('searchbox', { name: 'Suche' });
    await expect(search).toBeVisible();
    const main = page.getByRole('main');
    if (await main.isVisible()) expect((await box(search)).y).toBeLessThan((await box(main)).y);

    const nav = await openNavigation(page);
    const assigned = nav.getByRole('link', { name: 'Mir zugewiesen' });
    await expect(assigned).toBeVisible();
    await expect(nav.locator('a').nth(0)).toHaveText('Mir zugewiesen');
    if (!isPhone(page)) expect((await box(nav)).x).toBeLessThan(50);

    await assigned.click();
    await expect(page).toHaveURL(/\/assigned$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mir zugewiesen');

    await search.fill('Antrag');
    await search.press('Enter');
    await expect(page).toHaveURL(/\/search\?q=Antrag$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Suche');
    await expect(page.getByText('Keine Treffer für „Antrag“.')).toBeVisible();
});

// req: UX-02.1
test('light by default, ignores the system mode, switch to dark persists', async ({ browser, baseURL }) => {
    const context = await browser.newContext({ baseURL, colorScheme: 'dark' });
    const page = await context.newPage();
    await page.goto('/');
    const html = page.locator('html');
    await expect(html).toHaveAttribute('data-theme', 'light');
    // The lightness of the canvas (0 black, 1 white), whatever colour notation the browser reports.
    const lightness = () =>
        page.evaluate(() => {
            const context = document.createElement('canvas').getContext('2d')!;
            context.fillStyle = getComputedStyle(document.body).backgroundColor;
            context.fillRect(0, 0, 1, 1);
            const [r = 0, g = 0, b = 0] = context.getImageData(0, 0, 1, 1).data;
            return (r + g + b) / 765;
        });
    expect(await lightness()).toBeGreaterThan(0.9);

    const toggle = page.getByRole('banner').getByRole('switch', { name: 'Dunkles Design' });
    await expect(toggle).toHaveAttribute('aria-checked', 'false');
    await toggle.click();
    await expect(html).toHaveAttribute('data-theme', 'dark');
    expect(await lightness()).toBeLessThan(0.1);

    await page.reload();
    await expect(html).toHaveAttribute('data-theme', 'dark');

    await page.getByRole('switch', { name: 'Dunkles Design' }).click();
    await expect(html).toHaveAttribute('data-theme', 'light');
    expect(await lightness()).toBeGreaterThan(0.9);
    await context.close();
});

// req: UX-06.1
test('all texts are German and the page language is German', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
    for (const [path, title] of [
        ['/', 'Start'],
        ['/assigned', 'Mir zugewiesen'],
        ['/search?q=Antrag', 'Suche'],
    ]) {
        await page.goto(path);
        await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
        await expect(page).toHaveTitle(title);
        await openNavigation(page);
        const text = await page.locator('body').innerText();
        // Words the skeleton or an untranslated UI would show; technical jargon for stakeholders.
        for (const word of [
            'Laravel',
            'Documentation',
            'Search',
            'Assigned',
            'Dashboard',
            'Toggle',
            'undefined',
            'null',
        ]) {
            expect(text, `"${word}" on ${path}`).not.toContain(word);
        }
    }
});

// req: WI-02.1, CHT-02.1
test('the chat column on the right is never covered and can be collapsed', async ({ page }) => {
    await page.goto('/');
    const chat = page.getByRole('complementary', { name: 'Chat' });
    const main = page.getByRole('main');
    await expect(chat).toBeVisible();

    const viewport = page.viewportSize()!;
    const chatBox = await box(chat);
    expect(chatBox.x + chatBox.width).toBeGreaterThanOrEqual(viewport.width - 1);
    if (await main.isVisible()) expect(overlap(chatBox, await box(main))).toBe(false);

    // The chat stays on top: the element at its centre belongs to the chat.
    const onTop = await page.evaluate(
        ([x, y]) => !!document.elementFromPoint(x, y)?.closest('[aria-label="Chat"]'),
        [chatBox.x + chatBox.width / 2, chatBox.y + chatBox.height / 2],
    );
    expect(onTop).toBe(true);

    const toggle = chat.getByRole('button', { name: /Chat (ein|aus)klappen/ });
    const expandedBefore = await toggle.getAttribute('aria-expanded');
    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', expandedBefore === 'true' ? 'false' : 'true');
    // Collapsed or not, the column stays visible at the right edge.
    await expect(chat).toBeVisible();
    const after = await box(chat);
    expect(after.x + after.width).toBeGreaterThanOrEqual(viewport.width - 1);
    if (await main.isVisible()) expect(overlap(after, await box(main))).toBe(false);

    // An open navigation does not cover the chat either.
    const nav = await openNavigation(page);
    expect(overlap(await box(nav), await box(chat))).toBe(false);
});

test('no accessibility violations in light and dark, menu and chat open', async ({ page }) => {
    const axe = async (where: string) =>
        expect((await new AxeBuilder({ page }).analyze()).violations, where).toEqual([]);
    for (const path of ['/', '/assigned', '/search?q=Antrag']) {
        await page.goto(path);
        await axe(`${path} light`);
    }
    await page.goto('/');
    await page.getByRole('switch', { name: 'Dunkles Design' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await openNavigation(page);
    await axe('menu open, dark');
    // The chat column holds the space chat's buttons too (#30): the toggle by its ui id.
    const toggle = page.getByRole('complementary', { name: 'Chat' }).locator('[data-ui-id="chat.toggle"]');
    await toggle.click();
    await axe('chat toggled, dark');
});

test('the switch shows the applied theme after a reload', async ({ page }) => {
    await page.goto('/');
    await page.getByRole('switch', { name: 'Dunkles Design' }).click();
    await page.reload();
    await expect(page.getByRole('switch', { name: 'Dunkles Design' })).toHaveAttribute('aria-checked', 'true');
});

test('opening the menu on a phone does not change the stored chat choice', async ({ page }) => {
    test.skip(!isPhone(page), 'phone layout only');
    await page.goto('/');
    await page.getByRole('button', { name: 'Chat ausklappen' }).click();
    await page.getByRole('button', { name: 'Menü' }).click();
    await expect(page.getByRole('navigation', { name: 'Hauptnavigation' })).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('ulb.chat'))).toBe('open');
});
