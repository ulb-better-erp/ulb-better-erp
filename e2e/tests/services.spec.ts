import AxeBuilder from '@axe-core/playwright';

import { account } from './account';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issues #92 and #91 a user can see: the service register lists the demo services by their
// visibility, a new draft needs a team, a name and a short description, and the page names what the next
// decision point still needs, generated from the field table of the core data set 2.4; the register is a board of
// the five phases with the sub-columns "in Arbeit" and "bereit", and a filled draft marked ready waits for its
// approvals (whoever wrote it never approves; the move after the last approval is tested on the server); health
// metrics appear only on request (issue 93). The rules, the
// visibility for other accounts and REST/MCP parity are tested in crates/bundles/service-catalog and
// tests/service_catalog.rs.

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'service-catalog']);
    // The demo services belong to Team 1.1.1; its lead may create and edit drafts there.
    cli(['org:join', account().email, 'Team 1.1.1', '--manages']);
});

// req: SVC-06.2, SVC-09.1
test('the register lists the services of the library', async ({ page }) => {
    await page.goto('/services');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Servicekatalog');
    const list = page.getByRole('list', { name: 'Service Register' });
    await expect(list.getByRole('link', { name: 'Fernleihe öffnen' })).toBeVisible();
    await expect(list.getByRole('link', { name: 'Discovery-Suche öffnen' })).toBeVisible();
    await expect(list.getByRole('link', { name: 'Digitalisierung auf Abruf öffnen' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await list.getByRole('link', { name: 'Fernleihe öffnen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Fernleihe');
    await expect(page.getByText('Phase Betreiben · Status Aktiv')).toBeVisible();
    await expect(page.getByRole('region', { name: 'Bezug' })).toContainText('1,50 Euro je Bestellung');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});

// req: SVC-01.2, SVC-02.2, SVC-08.1
test('a new draft names what decision point 1 still needs until it is filled', async ({ page }) => {
    const name = `Scan-Service ${test.info().project.name}-${Date.now()}`;
    await page.goto('/services');
    const create = page.getByRole('form', { name: 'Neuer Serviceentwurf' });
    await create.getByLabel('Bezeichnung').fill(name);
    await create.getByLabel('Servicebeschreibung (kurz)').fill('Scans auf Bestellung.');
    await create.getByRole('button', { name: 'Entwurf anlegen' }).click();

    await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
    const gaps = page.getByRole('region', { name: 'Für Entscheidungspunkt 1 fehlt noch:' });
    await expect(gaps).toContainText('1.5 Servicebeschreibung (mittel)');
    await expect(gaps).toContainText('3.1 Zielgruppen');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    const edit = page.getByRole('form', { name: 'Kerndatensatz bearbeiten' });
    await edit.getByLabel('Servicebeschreibung (mittel)').fill('Gemeinfreie Bücher werden auf Wunsch gescannt.');
    await edit.getByLabel('Zielgruppen').fill('Forschende, Gäste');
    await edit.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Alles ausgefüllt, was Entscheidungspunkt 1 verlangt.')).toBeVisible();
    await expect(page.getByRole('region', { name: 'Akteure' })).toContainText('Forschende, Gäste');
});

// req: SVC-03.4
test('a filled draft marked ready waits on the board for its decision point', async ({ page }) => {
    const name = `Ausleihe-Service ${test.info().project.name}-${Date.now()}`;
    await page.goto('/services');
    const create = page.getByRole('form', { name: 'Neuer Serviceentwurf' });
    await create.getByLabel('Bezeichnung').fill(name);
    await create.getByLabel('Servicebeschreibung (kurz)').fill('Ausleihe nach Hause.');
    await create.getByRole('button', { name: 'Entwurf anlegen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
    const edit = page.getByRole('form', { name: 'Kerndatensatz bearbeiten' });
    await edit.getByLabel('Servicebeschreibung (mittel)').fill('Bücher für vier Wochen nach Hause.');
    await edit.getByLabel('Zielgruppen').fill('Studierende');
    await edit.getByRole('button', { name: 'Speichern' }).click();

    const decision = page.getByRole('region', { name: 'Entscheidungspunkt 1' });
    await decision.getByRole('button', { name: 'Bereit für Entscheidungspunkt 1' }).click();
    await expect(decision).toContainText('Entscheidungspunkt 1 steht an.');
    await expect(decision.getByRole('heading', { name: 'Freigaben' })).toBeVisible();
    await expect(decision.getByRole('button', { name: 'Freigeben' })).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await page.goto('/services');
    const ready = page.getByRole('list', { name: 'Idee: bereit für Entscheidungspunkt 1' });
    await expect(ready.getByRole('link', { name: `${name} öffnen` })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Betreiben' })).toBeVisible();
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    await ready.getByRole('link', { name: `${name} öffnen` }).click();
    await decision.getByRole('button', { name: 'Zurück in Arbeit' }).click();
    await expect(decision.getByRole('button', { name: 'Bereit für Entscheidungspunkt 1' })).toBeVisible();
});

// req: SVC-11.5
test('health metrics show only when asked for, each rating in words', async ({ page }) => {
    await page.goto('/services');
    await page.getByRole('link', { name: 'Fernleihe öffnen' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Fernleihe');
    const health = page.getByRole('region', { name: 'Kennzahlen' });
    await expect(health).not.toContainText('Verfügbarkeit');
    const show = health.getByRole('button', { name: 'Kennzahlen zeigen' });
    await expect(show).toHaveAttribute('aria-expanded', 'false');
    await show.click();
    await expect(health).toContainText('99,7 % · mindestens 99,5 % · im Ziel');
    await expect(health).toContainText('3 · höchstens 2 · außerhalb des Ziels');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    await health.getByRole('button', { name: 'Kennzahlen ausblenden' }).click();
    await expect(health).not.toContainText('Verfügbarkeit');
});
