import AxeBuilder from '@axe-core/playwright';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// Acceptance criteria of issue #98 a user can see: the department head writes an objective with a key result and a
// measure; the division above sees "Noch nicht freigegeben" and releases it. The rules and REST/MCP parity are
// tested in tests/strategy_okr.rs and the crate ulb-bundle-strategy-okr.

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
