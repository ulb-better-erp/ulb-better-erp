import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issues #98 and #99 a user can see: the department head writes an objective with a key result
// and a measure; the division above sees "Noch nicht freigegeben" and releases it; the team checks in and reads the
// central report; the roadmap shows measures by quarter. The rules and REST/MCP parity are tested in
// tests/strategy_okr.rs and the crate ulb-bundle-strategy-okr.

/** A quarter of its own per run, so parallel and repeated runs never share a unit's period. */
function ownPeriod(): string {
    const year = 2050 + Math.floor(Math.random() * 50);
    return `${year}-Q${1 + Math.floor(Math.random() * 4)}`;
}

// req: STR-01.1, STR-04.1, STR-06.1
test('the department head writes the OKR and the division releases them', async ({ browser, baseURL }) => {
    const period = ownPeriod();
    const head = newAccount('OkrLeitung');
    cli(['org:join', head.email, 'Abteilung 1.1', '--manages']);
    const page = await signIn(browser, baseURL, head);
    await page.goto(`/okr?period=${period}`);
    await expect(page.getByRole('heading', { level: 1, name: 'Strategie und OKR' })).toBeVisible();
    const department = page.getByRole('region', { name: 'Abteilung 1.1 (Abteilung)' });
    await department.getByLabel('Neues Ziel').fill('Katalog öffnen');
    await department.getByRole('button', { name: 'Ziel hinzufügen' }).click();
    const objective = department.getByRole('listitem').filter({ hasText: 'Katalog öffnen' }).first();
    await expect(objective).toBeVisible();
    await objective.getByLabel('Schlüsselergebnis').fill('Datensätze als RDF');
    await objective.getByLabel('Einheit', { exact: true }).fill('%');
    await objective.getByLabel('Ausgangswert').fill('0');
    await objective.getByLabel('Zielwert').fill('80');
    await objective.getByRole('button', { name: 'Schlüsselergebnis hinzufügen' }).click();
    await expect(objective).toContainText('Datensätze als RDF: 0 → 80 %, noch kein Stand');
    await objective.getByLabel('Stand von Datensätze als RDF').fill('20');
    await objective.getByRole('button', { name: 'Stand speichern' }).click();
    await expect(objective).toContainText('erreicht 20 %');
    await expect(objective).toContainText('Fortschritt 25 %');
    await objective.getByLabel('Neue Maßnahme').fill('Altdaten migrieren');
    await objective.getByRole('button', { name: 'Maßnahme hinzufügen' }).click();
    await expect(objective.getByRole('list', { name: 'Maßnahmen von Katalog öffnen' })).toContainText(
        'Altdaten migrieren',
    );
    await expect(department).toContainText('Noch nicht freigegeben');
    // The head does not release the own OKR.
    await expect(department.getByRole('button', { name: 'OKR von Abteilung 1.1 freigeben' })).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    const divisionHead = newAccount('OkrDezernat');
    cli(['org:join', divisionHead.email, 'Dezernat 1', '--manages']);
    const division = await signIn(browser, baseURL, divisionHead);
    await division.goto(`/okr?period=${period}`);
    const below = division.getByRole('region', { name: 'Abteilung 1.1 (Abteilung)' });
    await expect(below).toContainText('Noch nicht freigegeben');
    await below.getByRole('button', { name: 'OKR von Abteilung 1.1 freigeben' }).click();
    await expect(below).toContainText('Freigegeben am');
});

// req: STR-03.1, STR-05.1
test('everyone reads the strategy and how the units contribute to it', async ({ browser, baseURL }) => {
    cli(['demo:seed', '--only', 'strategy-okr']);
    const member = newAccount('OkrMitglied');
    cli(['org:join', member.email, 'Team 1.1.1']);
    const page = await signIn(browser, baseURL, member);
    await page.goto('/okr');
    await expect(page.getByRole('region', { name: 'Direktion (Direktion)' })).toContainText(
        'Strategie, braucht keine Freigabe',
    );
    const department = page.getByRole('region', { name: 'Abteilung 1.1 (Abteilung)' });
    await expect(department).toContainText('Katalog als Linked Data anbieten');
    await expect(department).toContainText('Trägt bei zu');
    await expect(page.getByRole('region', { name: 'Stabsreferat (Stabsreferat)' })).toContainText(
        'Strategieprozess jährlich moderieren',
    );
    // A member writes nothing.
    await expect(page.getByRole('button', { name: 'Ziel hinzufügen' })).toHaveCount(0);
});

// req: STR-08.1
test('the team checks in together and the report shows it', async ({ browser, baseURL }) => {
    const period = ownPeriod();
    const head = newAccount('OkrBerichtLeitung');
    cli(['org:join', head.email, 'Abteilung 1.1', '--manages']);
    const page = await signIn(browser, baseURL, head);
    await page.goto(`/okr?period=${period}`);
    const department = page.getByRole('region', { name: 'Abteilung 1.1 (Abteilung)' });
    await department.getByLabel('Neues Ziel').fill('Bericht prüfen');
    await department.getByRole('button', { name: 'Ziel hinzufügen' }).click();
    const objective = department.getByRole('listitem').filter({ hasText: 'Bericht prüfen' }).first();
    await objective.getByLabel('Schlüsselergebnis').fill('Geprüfte Datensätze');
    await objective.getByLabel('Ausgangswert').fill('0');
    await objective.getByLabel('Zielwert').fill('10');
    await objective.getByRole('button', { name: 'Schlüsselergebnis hinzufügen' }).click();
    await expect(objective).toContainText('Noch kein Check-in');

    // A member of the department, without the role "Leitung", checks in with a note.
    const colleague = newAccount('OkrTeam');
    cli(['org:join', colleague.email, 'Abteilung 1.1']);
    const team = await signIn(browser, baseURL, colleague);
    await team.goto(`/okr?period=${period}`);
    const shown = team
        .getByRole('region', { name: 'Abteilung 1.1 (Abteilung)' })
        .getByRole('listitem')
        .filter({ hasText: 'Bericht prüfen' })
        .first();
    await shown.getByLabel('Stand von Geprüfte Datensätze').fill('4');
    await shown.getByLabel('Notiz zum Check-in von Geprüfte Datensätze').fill('Im Team besprochen');
    await shown.getByRole('button', { name: 'Stand speichern' }).click();
    await expect(shown).toContainText('Erster Check-in am');
    await expect(team.getByRole('button', { name: 'Schlüsselergebnis hinzufügen' })).toHaveCount(0);

    await team.getByRole('link', { name: 'Check-in-Bericht', exact: true }).click();
    await expect(team.getByRole('heading', { level: 1, name: 'Check-in-Bericht' })).toBeVisible();
    const report = team.getByRole('region', { name: 'Abteilung 1.1 (Abteilung)' });
    const row = report.getByRole('row').filter({ hasText: 'Geprüfte Datensätze' });
    await expect(row).toContainText('erreicht 4');
    await expect(row).toContainText('Im Team besprochen');
    await expect(row).toContainText('1 Check-ins');
    expect((await new AxeBuilder({ page: team }).analyze()).violations).toEqual([]);
});

// req: STR-09.1, STR-10.1
test('the roadmap shows measures by quarter with work items as numbers', async ({ browser, baseURL }) => {
    cli(['demo:seed', '--only', 'strategy-okr']);
    const member = newAccount('OkrRoadmap');
    cli(['org:join', member.email, 'Team 1.1.1']);
    const page = await signIn(browser, baseURL, member);
    await page.goto('/okr');
    await page.getByRole('link', { name: 'Maßnahmen und Roadmap', exact: true }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Maßnahmen und Roadmap' })).toBeVisible();
    const year = new Date().getFullYear();
    const first = page.getByRole('region', { name: `Abteilung 1.1: 1. Quartal ${year}` });
    await expect(first).toContainText('Altdaten der Katalogsuche migrieren');
    await expect(first).toContainText('2 Work Items: 1 offen, 1 erledigt');
    await expect(page.getByRole('region', { name: `Abteilung 1.1: 2. Quartal ${year}` })).toContainText(
        'Schnittstelle für Linked Data bereitstellen',
    );
    // Work items appear only as numbers, never by title.
    await expect(page.getByText('Katalogexport beschleunigen')).toHaveCount(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
