import AxeBuilder from '@axe-core/playwright';
import { type Browser, type BrowserContextOptions, type Page } from '@playwright/test';

import { expect, test } from './fixtures';
import { MISSING, pagePaths, serverPagePaths } from './pages';

// Page walk of the design system (#226; okf/design/checks.md): every page
// route the server lists, signed out and signed in, light and dark, on the
// desktop and phone projects. Rules: DS-A11Y-01 (axe), DS-A11Y-04 and
// DS-LAY-04 (reflow at 320 CSS px), DS-THM-02 (dark surfaces), DS-COL-04,
// DS-LAY-05 (a link to the statement on accessibility).

const TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const THEMES = ['light', 'dark'] as const;
type Theme = (typeof THEMES)[number];

/** Relative luminance-like lightness 0..1 of a computed colour (`rgb()`, `oklch()`), or null when transparent. */
export function lightness(colour: string): number | null {
    const oklch = /^oklch\(([\d.]+)(%?)/.exec(colour);
    if (oklch) return Number(oklch[1]) / (oklch[2] ? 100 : 1);
    const rgb = /^rgba?\(([\d.]+),?\s*([\d.]+),?\s*([\d.]+)(?:,?\s*\/?\s*([\d.]+))?/.exec(colour);
    if (!rgb) throw new Error(`unknown colour ${colour}`);
    if (rgb[4] !== undefined && Number(rgb[4]) === 0) return null;
    return (0.2126 * Number(rgb[1]) + 0.7152 * Number(rgb[2]) + 0.0722 * Number(rgb[3])) / 255;
}

/** Opens `path` with `theme` stored; returns the page, or null when the path redirects away or answers no HTML page. */
async function open(browser: Browser, options: BrowserContextOptions, theme: Theme, path: string) {
    const context = await browser.newContext(options);
    await context.addInitScript((value) => window.localStorage.setItem('ulb.theme', value), theme);
    const page = await context.newPage();
    const response = await page.goto(path);
    const html = (response?.headers()['content-type'] ?? '').startsWith('text/html');
    if (!html || new URL(page.url()).pathname !== path) {
        await context.close();
        return null;
    }
    await expect(page.locator('#app[data-page], [data-page]').first()).toBeAttached();
    return page;
}

async function darkSurfaces(page: Page) {
    return page.evaluate(() => {
        const effective = (element: Element | null): string => {
            for (let node = element; node; node = node.parentElement) {
                const colour = getComputedStyle(node).backgroundColor;
                if (colour !== 'rgba(0, 0, 0, 0)' && colour !== 'transparent') return colour;
            }
            return getComputedStyle(document.documentElement).backgroundColor;
        };
        return { body: effective(document.body), main: effective(document.querySelector('main')) };
    });
}

/** The surfaces whose lightness does not fit `theme`: light above 0.5, dark below. */
export function surfaceProblems(surfaces: Record<string, string>, theme: Theme): string[] {
    return Object.entries(surfaces)
        .filter(([, colour]) => {
            const light = lightness(colour);
            return light === null || (theme === 'dark' ? light >= 0.5 : light <= 0.5);
        })
        .map(([part, colour]) => `${part} is ${colour}`);
}

test('the walk takes every GET page route the server lists', () => {
    const routes = [
        { methods: ['GET', 'HEAD'], uri: '/', middleware: [] },
        { methods: ['GET', 'HEAD'], uri: '/brand-new-page/{id}', middleware: [] },
        { methods: ['POST'], uri: '/logout', middleware: [] },
        { methods: ['GET', 'HEAD'], uri: '/api/spaces', middleware: [] },
        { methods: ['GET', 'HEAD'], uri: '/mcp', middleware: [] },
        { methods: ['GET', 'HEAD'], uri: '/_workflow/resume', middleware: [] },
        { methods: ['ANY'], uri: '/{fallback}', middleware: [] },
    ];
    expect(pagePaths(routes)).toEqual(['/', '/brand-new-page/1', MISSING]);
    expect(lightness('rgb(255, 255, 255)')).toBeCloseTo(1);
    expect(lightness('oklch(21% 0.006 285.885)')).toBeCloseTo(0.21);
    expect(surfaceProblems({ body: 'rgb(255, 255, 255)', main: 'rgba(0, 0, 0, 0)' }, 'light')).toEqual([
        'main is rgba(0, 0, 0, 0)',
    ]);
    expect(surfaceProblems({ body: 'rgb(255, 255, 255)' }, 'dark')).toEqual(['body is rgb(255, 255, 255)']);
    expect(surfaceProblems({ body: 'oklch(21% 0.006 285.885)' }, 'dark')).toEqual([]);
    expect(lightness('oklch(0.21 0.006 285.885)')).toBeCloseTo(0.21);
    expect(lightness('rgba(0, 0, 0, 0)')).toBeNull();
});

const paths = serverPagePaths();

test('the server lists the known pages', () => {
    for (const path of ['/login', '/', '/assigned', '/search', MISSING]) expect(paths).toContain(path);
});

for (const visitor of ['signed out', 'signed in'] as const) {
    for (const theme of THEMES) {
        test.describe(`${visitor}, ${theme}`, () => {
            for (const path of paths) {
                test(`${path}: axe, reflow, theme`, async ({ browser, baseURL, storageState }, info) => {
                    const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = info.project.use;
                    const options: BrowserContextOptions = {
                        baseURL,
                        viewport,
                        userAgent,
                        deviceScaleFactor,
                        isMobile,
                        hasTouch,
                        storageState: visitor === 'signed in' ? storageState : undefined,
                    };
                    const page = await open(browser, options, theme, path);
                    test.skip(page === null, `${path} is no page for a ${visitor} visitor`);

                    const where = `${path} ${visitor} ${theme} ${info.project.name}`;
                    const axe = await new AxeBuilder({ page: page! }).withTags(TAGS).analyze();
                    expect(
                        axe.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`),
                        `DS-A11Y-01 ${where}`,
                    ).toEqual([]);

                    // DS-LAY-05: statement, privacy notice and imprint one press away on every page (#240, #271).
                    {
                        // On a phone the navigation is mounted only while the menu is open.
                        const menu = page!.locator('[data-ui-id="shell.menu"]');
                        if ((await menu.count()) > 0 && (await menu.isVisible())) await menu.click();
                        for (const link of ['shell.accessibility', 'shell.privacy', 'shell.imprint']) {
                            await expect(
                                page!.locator(`[data-ui-id="${link}"]`),
                                `DS-LAY-05 ${link} ${where}`,
                            ).toHaveCount(1);
                        }
                    }

                    await page!.reload();
                    // Polled: right after a reload the stylesheet and the theme class may not be
                    // applied yet (a transparent body was seen once); a real wrong surface stays
                    // wrong and fails after the expect timeout of the config (a fixed timeout
                    // option is refused by driver-readiness.spec.ts).
                    await expect
                        .poll(async () => surfaceProblems(await darkSurfaces(page!), theme), {
                            message: `DS-THM-01/02 ${where}`,
                        })
                        .toEqual([]);
                    await page!.context().close();

                    const narrow = await open(
                        browser,
                        { ...options, viewport: { width: 320, height: 640 } },
                        theme,
                        path,
                    );
                    if (narrow) {
                        const { scroll, client } = await narrow.evaluate(() => ({
                            scroll: document.documentElement.scrollWidth,
                            client: document.documentElement.clientWidth,
                        }));
                        expect(scroll, `DS-LAY-04 reflow at 320 CSS px: ${where}`).toBeLessThanOrEqual(client);
                        await narrow.context().close();
                    }
                });
            }
        });
    }
}
