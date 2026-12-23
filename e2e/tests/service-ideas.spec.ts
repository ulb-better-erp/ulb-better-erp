import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// SLC-09.3 and SLC-09.4 (issue 709) as a user sees them: on the portal anyone in the library hands a service idea
// to a team whose intake is open; it is listed under their ideas, and services with a similar name are named.
// Who may open an intake, the draft's persons, the limit and hidden services are tested in tests/service_ideas.rs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'service-catalog']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

test('an idea from the portal is listed with similar services @SLC-09.3:e22e', async ({ page }) => {
    const name = `Fernleihe für Gäste ${test.info().project.name}-${Date.now()}`;
    await page.goto('/portal');
    const ideas = page.getByRole('region', { name: 'Ideen für neue Dienste' });
    await ideas.getByLabel('An wen geht die Idee').selectOption({ label: 'Ideen für Team 1.1.1' });
    await ideas.getByLabel('Name der Idee').fill(name);
    await ideas.getByLabel('Worum geht es? (kurz)').fill('Fernleihe auch für Gäste der Bibliothek.');
    await ideas.getByRole('button', { name: 'Idee einreichen' }).click();

    await expect(ideas.getByRole('status')).toContainText('Danke, Ihre Idee ist eingereicht.');
    const similar = ideas.getByRole('list', { name: /Diese Dienste klingen ähnlich/ });
    await expect(similar.getByRole('link', { name: /Fernleihe$/ })).toHaveCount(1);
    const mine = ideas.getByRole('list', { name: 'Meine Ideen' });
    await expect(mine.getByText(name)).toBeVisible();
    await expect(mine.getByRole('listitem').filter({ hasText: name })).toContainText('Phase Idee');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
