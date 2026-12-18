import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #108 a user can see: the division reads the released half-year report of
// Abteilung 1.1 (demo data); the directorate sees no half years; the head of the department is offered the
// release, the division never. The rules and REST/MCP parity are in tests/metrics_reports_release.rs and the
// crate ulb-bundle-metrics-reports.

const lastHalf = `2. Halbjahr ${new Date().getFullYear() - 1}`;

// req: KPI-04.1, KPI-05.1
test('the division reads the released report, the directorate only years', async ({ browser, baseURL }) => {
    cli(['demo:seed', '--only', 'metrics-reports']);
    const divisionHead = newAccount('BerichtDezernat');
    cli(['org:join', divisionHead.email, 'Dezernat 1', '--manages']);
    const page = await signIn(browser, baseURL, divisionHead);
    await page.goto('/service-metrics/reports');
    await expect(page.getByRole('heading', { level: 1, name: 'Kennzahlen-Berichte' })).toBeVisible();
    const department = page.getByRole('region', { name: 'Berichte von Abteilung 1.1' });
    await expect(department).toContainText('Sie sehen freigegebene Halbjahres- und Jahresberichte.');
    await expect(department).toContainText('Noch nicht freigegeben');
    // Nobody above can force a release.
    await expect(department.getByRole('button', { name: /freigeben$/ })).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    await department.getByRole('link', { name: `Bericht ${lastHalf} von Abteilung 1.1 öffnen` }).click();
    await expect(page.getByRole('heading', { level: 1, name: `Bericht ${lastHalf}: Abteilung 1.1` })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Katalogsuche' })).toContainText('Bereitstellungen in Produktion');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    const director = newAccount('BerichtDirektion');
    cli(['org:join', director.email, 'Direktion', '--manages']);
    const top = await signIn(browser, baseURL, director);
    await top.goto('/service-metrics/reports');
    const seen = top.getByRole('region', { name: 'Berichte von Abteilung 1.1' });
    await expect(seen).toContainText('Sie sehen freigegebene Jahresberichte.');
    await expect(seen).not.toContainText('Halbjahr');

    const head = newAccount('BerichtLeitung');
    cli(['org:join', head.email, 'Abteilung 1.1', '--manages']);
    const own = await signIn(browser, baseURL, head);
    await own.goto('/service-metrics/reports');
    await expect(own.getByRole('region', { name: 'Berichte von Abteilung 1.1' })).toContainText(
        'Sie leiten diese Einheit.',
    );
});
