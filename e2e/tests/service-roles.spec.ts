import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// SLC-09 (issue 709) as a user sees it: a new draft shows its creator as product owner, editors name further
// persons, and the register groups the five phases as the handbook does. Who may name whom, REST/MCP parity and the
// refusals are tested in tests/service_parties.rs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'service-catalog']);
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

test('the register groups the phases as the handbook does @SLC-09.13:ac73', async ({ page }) => {
    await page.goto('/services');
    const list = page.getByRole('list', { name: 'Service Register' });
    await expect(list.getByText('Service Creation')).toHaveCount(1);
    await expect(list.getByText('Service Engineering')).toHaveCount(2);
    await expect(list.getByText('Service Management')).toHaveCount(2);
    await list.getByRole('link', { name: 'Fernleihe öffnen' }).click();
    await expect(page.getByText('Service Management · Phase Betreiben')).toBeVisible();
});

test('a new draft shows its creator as product owner @SLC-09.1:8f01', async ({ page }) => {
    const name = `Rollen-Dienst ${test.info().project.name}-${Date.now()}`;
    await page.goto('/services');
    const create = page.getByRole('form', { name: 'Neuer Serviceentwurf' });
    await create.getByLabel('Bezeichnung').fill(name);
    await create.getByLabel('Servicebeschreibung (kurz)').fill('Rollen je Phase.');
    await create.getByRole('button', { name: 'Entwurf anlegen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);

    const persons = page.getByRole('region', { name: 'Wer den Dienst trägt' });
    const list = persons.getByRole('list', { name: 'Wer den Dienst trägt' });
    await expect(list.getByRole('listitem')).toHaveCount(1);
    await expect(list).toContainText(': Product Owner');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await persons.getByLabel('Rolle').selectOption({ label: 'Projektleitung' });
    await persons.getByRole('button', { name: 'Nennen' }).click();
    await expect(list.getByRole('listitem')).toHaveCount(2);
    await expect(list).toContainText(': Projektleitung');
    await expect(persons.getByRole('button', { name: /als Product Owner nennen$/ })).toHaveCount(0);
});
