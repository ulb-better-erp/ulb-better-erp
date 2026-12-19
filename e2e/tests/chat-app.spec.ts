import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #762 (CHT-11) a user can see: the chat as an installable app of its own
// under /chat-app: only the chat, signed in like the platform, the app's code cached and nothing else.

const own = 'Raum Team 1.1.1';

test.beforeAll(() => {
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

// req: CHT-11.1
test('the app offers a manifest with its own start address and registers its worker for its scope', async ({
    page,
}) => {
    await page.goto('/chat-app/start');
    const href = await page.locator('link[rel="manifest"]').getAttribute('href');
    expect(href).toBe('/chat-app/manifest.webmanifest');
    const manifest = (await (await page.request.get(href!)).json()) as { start_url: string; scope: string };
    expect(manifest.start_url).toBe('/chat-app/start');
    expect(manifest.scope).toBe('/chat-app/');
    const scope = await page.evaluate(async () => (await navigator.serviceWorker.ready).scope);
    expect(new URL(scope).pathname).toBe('/chat-app/');
});

// req: CHT-11.2
test('the app shows only the chat of the persons spaces, and a link to the platform opens in the browser', async ({
    page,
}) => {
    await page.goto('/chat-app/start');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Chat');
    // No navigation, no work area of the platform.
    await expect(page.getByRole('navigation')).toHaveCount(0);
    const space = page.getByRole('combobox', { name: 'Raum' });
    await space.selectOption({ label: own });
    const text = `Aus der App ${test.info().project.name} ${Date.now().toString(36)}`;
    await page.getByRole('textbox', { name: 'Nachricht' }).fill(text);
    await page.getByRole('button', { name: 'Senden' }).click();
    await expect(page.getByRole('list', { name: 'Chat' }).getByText(text)).toBeVisible();
    // The platform is one link away, in a new browser window.
    const platform = page.getByRole('link', { name: 'Plattform im Browser öffnen' });
    await expect(platform).toHaveAttribute('target', '_blank');
});

// req: CHT-11.3
test('a signed out visitor gets the sign-in, and a signed in person has the session of the platform', async ({
    page,
    browser,
}) => {
    const signedOut = await browser.newContext({
        baseURL: test.info().project.use.baseURL,
        storageState: { cookies: [], origins: [] },
    });
    const guest = await signedOut.newPage();
    await guest.goto('/chat-app/start');
    await expect(guest).toHaveURL(/\/login/);
    await signedOut.close();
    // The same session reaches both: the chat commands answer for the person of the app.
    await page.goto('/chat-app/start');
    expect((await page.request.get('/api/spaces')).status()).toBe(200);
});

// req: CHT-11.4
test('the app asks for notifications only on a button and does not raise any before', async ({ page }) => {
    await page.addInitScript(() => {
        const raised: string[] = [];
        (window as unknown as { raised: string[] }).raised = raised;
        const Original = window.Notification;
        window.Notification = class extends Original {
            constructor(title: string, options?: NotificationOptions) {
                super(title, options);
                raised.push(title);
            }
        };
    });
    await page.goto('/chat-app/start');
    await expect(page.getByRole('button', { name: 'Benachrichtigungen erlauben' })).toBeVisible();
    expect(await page.evaluate(() => (window as unknown as { raised: string[] }).raised)).toEqual([]);
});

// req: CHT-11.1
test('the worker caches the apps code only and an offline start shows the offline page', async ({ page, context }) => {
    await page.goto('/chat-app/start');
    await page.evaluate(async () => void (await navigator.serviceWorker.ready));
    // The worker takes the page over after it claimed it; one reload so code is fetched through it.
    await page.reload();
    await expect(page.getByRole('textbox', { name: 'Nachricht' })).toBeVisible();
    const cached = await page.evaluate(async () => {
        const urls: string[] = [];
        for (const name of await caches.keys())
            for (const request of await (await caches.open(name)).keys()) urls.push(new URL(request.url).pathname);
        return urls;
    });
    expect(cached).toContain('/chat-app/offline.html');
    for (const path of cached)
        expect(path === '/chat-app/offline.html' || path.startsWith('/build/assets/'), path).toBe(true);

    await context.setOffline(true);
    // Offline the load fails by design; the worker answers with its offline page.
    await page.goto('/chat-app/start').catch((error: unknown) => {
        expect(String(error)).toContain('ERR_INTERNET_DISCONNECTED');
    });
    await expect(page.getByRole('heading', { name: 'Keine Verbindung' })).toBeVisible();
    await context.setOffline(false);
});

// req: CHT-11.5
test('the app has no accessibility violations and is reachable by keyboard', async ({ page }) => {
    await page.goto('/chat-app/start');
    await expect(page.getByRole('textbox', { name: 'Nachricht' })).toBeVisible();
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations).toEqual([]);
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => document.activeElement?.tagName)).not.toBe('BODY');
});

// req: CHT-11.1
test('the chat column of the platform offers the chat as an app', async ({ page }) => {
    await page.goto('/');
    const column = page.getByRole('complementary', { name: 'Chat' });
    const expand = column.getByRole('button', { name: 'Chat ausklappen' });
    if (await expand.isVisible()) await expand.click();
    await column.getByRole('link', { name: 'Als App öffnen' }).click();
    await expect(page).toHaveURL(/\/chat-app\/start$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Chat');
});

// req: CHT-11.2
test('a link to a page of the platform opens in the browser and leaves the app where it is', async ({ page }) => {
    await page.goto('/chat-app/start');
    const popup = page.waitForEvent('popup');
    await page.getByRole('link', { name: 'Datenschutz' }).click();
    expect(new URL((await popup).url()).pathname).toBe('/datenschutz');
    await expect(page).toHaveURL(/\/chat-app\/start$/);
});
