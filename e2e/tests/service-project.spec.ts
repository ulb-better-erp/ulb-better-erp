import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// SLC-09.5 to SLC-09.8 (issue 709) as a user sees them: the demo draft Discovery-Suche has the team's space as its
// project (e2e names that space "Raum Team 1.1.1"); its page shows the space and what decision point 3 still needs, and the space page names the draft.
// Linking rules, progress counts and who reads what are tested in tests/service_project.rs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'service-catalog']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

test('the space page names the draft whose project it is @SLC-09.6:1fab', async ({ page }) => {
    await page.goto('/services');
    await page
        .getByRole('list', { name: 'Service Register' })
        .getByRole('link', { name: 'Discovery-Suche öffnen' })
        .click();
    const project = page.getByRole('region', { name: 'Projekt und was noch fehlt' });
    await expect(project.getByRole('heading', { name: 'Für Entscheidungspunkt 3 fehlt noch' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await project.getByRole('link', { name: /^Space .+ öffnen$/ }).click();
    await expect(page).toHaveURL(/\/spaces\/\d+$/);
    await expect(page.getByText('Projekt des Serviceentwurfs')).toBeVisible();
    await expect(
        page.getByRole('link', { name: /Discovery-Suche · Service Engineering · Phase Konzipieren/ }),
    ).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
