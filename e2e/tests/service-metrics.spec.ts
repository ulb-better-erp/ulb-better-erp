import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #107 a user can see: the department head reads the DORA metrics of the services
// of the teams below in plain words; a member without the key sees none. The rules, the read from GitLab and
// REST/MCP parity are tested in tests/metrics_reports.rs and the crate ulb-bundle-metrics-reports.

// req: KPI-01.2, KPI-02.1
test('the department head reads the metrics of a service in plain words', async ({ browser, baseURL }) => {
    // The demo: Katalogsuche (Team 1.1.1) deploys about twice a week, the viewer (Team 1.1.2) about three
    // times a month.
    cli(['demo:seed', '--only', 'metrics-reports']);
    const head = newAccount('Kennzahlen');
    cli(['org:join', head.email, 'Abteilung 1.1', '--manages']);
    const page = await signIn(browser, baseURL, head);
    await page.goto('/service-metrics');
    await expect(page.getByRole('heading', { level: 1, name: 'Kennzahlen' })).toBeVisible();
    const tabs = page.getByRole('navigation', { name: 'Services' });
    await expect(tabs.getByRole('link', { name: 'Kennzahlen von Katalogsuche zeigen' })).toHaveAttribute(
        'aria-current',
        'page',
    );
    const delivery = page.getByRole('region', { name: 'Lieferung (DORA)' });
    await expect(delivery).toContainText('etwa 2-mal pro Woche');
    await expect(delivery).toContainText('Bereitstellungen in Produktion');
    await expect(delivery).toContainText('Median vom Merge bis Produktion');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await tabs.getByRole('link', { name: 'Kennzahlen von Viewer für Digitalisate zeigen' }).click();
    await expect(delivery).toContainText('etwa 3-mal im Monat');
    await expect(delivery).toContainText('0 %');
});

// req: KPI-02.1
test('a member without the key sees no metrics', async ({ browser, baseURL }) => {
    cli(['demo:seed', '--only', 'metrics-reports']);
    const member = newAccount('OhneKennzahlen');
    cli(['org:join', member.email, 'Team 1.1.1']);
    const page = await signIn(browser, baseURL, member);
    await page.goto('/service-metrics');
    await expect(page.getByText('Für dich sind keine Kennzahlen freigegeben.')).toBeVisible();
    const hidden = await page.request.get('/service-metrics?service=default%2Fkatalogsuche');
    expect(hidden.status()).toBe(404);
});
