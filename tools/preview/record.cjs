// Records the Inertia page objects and API answers of a running instance, per account.
const { chromium } = require('playwright');
const fs = require('node:fs');
(async () => {
    const [base, out, password, ...accounts] = process.argv.slice(2);
    const browser = await chromium.launch();
    const data = { users: {}, anonymous: {} };
    // Logged out: the login page.
    {
        const ctx = await browser.newContext();
        const page = await ctx.newPage();
        await page.goto(base + '/login');
        data.anonymous['/login'] = JSON.parse(await page.locator('script[data-page]').textContent());
        await ctx.close();
    }
    for (const account of accounts) {
        const [email, label] = account.split('=');
        const ctx = await browser.newContext({ viewport: { width: 1400, height: 900 } });
        const page = await ctx.newPage();
        const api = {};
        page.on('response', async (r) => {
            const u = new URL(r.url());
            if (!u.pathname.startsWith('/api/') && !u.pathname.startsWith('/broadcasting')) return;
            try {
                api[u.pathname + u.search] = {
                    status: r.status(),
                    body: await r.text(),
                    type: r.headers()['content-type'] || '',
                };
            } catch {}
        });
        await page.goto(base + '/login');
        await page.locator('input[name=email]').fill(email);
        await page.locator('input[type=password]').fill(password);
        await Promise.all([page.waitForURL((u) => !u.pathname.startsWith('/login')), page.keyboard.press('Enter')]);
        await page.waitForLoadState('networkidle');
        const version = JSON.parse(await page.locator('script[data-page]').textContent()).version;
        const pages = {};
        const queue = ['/', '/assigned', '/aenderungen', '/search?q=Katalog', '/search?q=Team', '/search?q=Anna'];
        // Pages without a query first; filter combinations (two or more parameters) are skipped,
        // so the catalog's filters do not use up the budget before the detail pages.
        const later = [];
        while ((queue.length || later.length) && Object.keys(pages).length < 300) {
            const url = queue.length ? queue.shift() : later.shift();
            if (url in pages) continue;
            const res = await page.evaluate(
                async ([url, version]) => {
                    const r = await fetch(url, {
                        headers: {
                            'X-Inertia': 'true',
                            'X-Inertia-Version': version,
                            'X-Requested-With': 'XMLHttpRequest',
                        },
                    });
                    return { status: r.status, text: await r.text() };
                },
                [url, version],
            );
            let obj;
            try {
                obj = JSON.parse(res.text);
            } catch {
                pages[url] = null;
                continue;
            }
            // Only Inertia pages; a link to a download or another app is not a page of the preview.
            if (!obj || typeof obj.component !== 'string') {
                pages[url] = null;
                continue;
            }
            try {
                await page.goto(base + url);
                await page.waitForLoadState('networkidle');
            } catch (e) {
                console.warn('skipped', url, String(e).split('\n')[0]);
                pages[url] = null;
                continue;
            }
            pages[url] = obj;
            const hrefs = await page.locator('a[href]').evaluateAll((as) => as.map((a) => a.getAttribute('href')));
            for (const h of hrefs) {
                if (!h || /^(https?:|#|mailto:)/.test(h)) continue;
                const u = new URL(h, 'http://x');
                const p = u.pathname + u.search;
                if (p.startsWith('/logout') || p in pages || [...u.searchParams.keys()].length > 1) continue;
                (u.search ? later : queue).push(p);
            }
        }
        for (const k of Object.keys(pages)) if (pages[k] === null) delete pages[k];
        data.users[email] = { label, pages, api };
        console.log(email, Object.keys(pages).join(' '), 'api:', Object.keys(api).join(' '));
        await ctx.close();
    }
    fs.writeFileSync(out, JSON.stringify(data));
    await browser.close();
})().catch((e) => {
    console.error(e);
    process.exit(1);
});
