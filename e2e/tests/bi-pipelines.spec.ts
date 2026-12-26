import AxeBuilder from '@axe-core/playwright';
import { type Locator, type Page } from '@playwright/test';

import { newAccount, signIn } from './accounts';
import { cli } from './cli';
import { expect, test } from './fixtures';

// The node editor of issue #422 as a developer uses it: the demo pipeline's shape built on the canvas with the mouse,
// in the list with the keyboard alone and as pasted code is each time the same file (PIPE-01, PIPE-02, PIPE-12); code
// and nodes turn into each other without a change (PIPE-04); a mistake in the code loses nothing (PIPE-07). Rights,
// the draft check on REST and MCP and saving at once are tested in tests/bi_pipeline_editor.rs, the functions behind
// canvas and list in resources/js/bi/pipeline.test.ts.

const OPAC = 'component:default/opac';
const API = '/api/catalog/component/default/opac';
const TITLE = 'OPAC tickets per day';
const DOC = 'Tickets of the OPAC per day, state and channel.';

const SOURCE = { name: 'bronze_tickets', doc: 'Tickets from the REST API, one raw JSON document per row.' };
const SILVER = {
    name: 'silver_tickets',
    doc: 'One row per ticket with its day, state and channel.',
    sql: [
        'SELECT',
        "    (doc->>'id')::bigint AS id,",
        "    (doc->>'created_at')::date AS day,",
        "    doc->>'state' AS state,",
        "    doc->>'channel' AS channel",
        'FROM {bronze_tickets}',
    ].join('\n'),
};
const GOLD = {
    name: 'gold_opac_tickets_per_day',
    doc: 'Tickets per day, state and channel.',
    sql: 'SELECT day, state, channel, count(*) AS ticket_count\nFROM {silver_tickets}\nGROUP BY day, state, channel',
};

const query = (sql: string) =>
    sql
        .split('\n')
        .map((line) => `        ${line}`)
        .join('\n');

/** The file every way of building must give. The key is short, so the header stays on one line. */
const fileOf = (key: string, title = TITLE) => `"""${DOC}"""

from ulb_pipelines import pipeline, source, sql

pipeline(key="${key}", title="${title}", schedule="@daily")


@source(api="${API}", services=["${OPAC}"])
def ${SOURCE.name}():
    """${SOURCE.doc}"""


@sql(layer="silver")
def ${SILVER.name}(${SOURCE.name}):
    """${SILVER.doc}"""
    return """
${query(SILVER.sql)}
        """


@sql(layer="gold")
def ${GOLD.name}(${SILVER.name}):
    """${GOLD.doc}"""
    return """
${query(GOLD.sql)}
        """
`;

/** A key of its own for each run, so a rerun on the same database starts a new pipeline (at most 23 characters). */
function newKey(way: string): string {
    const { project, parallelIndex } = test.info();
    return `e2e_${way}_${project.name[0]}${parallelIndex}_${Date.now().toString(36)}`;
}

// The pipeline keys are given only at the root (`org:join --manages` leaves them out), so an administrator of its own
// builds here; the shared e2e account stays without them.
let author: { email: string; password: string };

test.beforeAll(() => {
    cli(['demo:seed', '--only', 'bi-platform']);
    author = newAccount('Pipelines');
    cli(['roles:bootstrap', author.email]);
});

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (scope: Page | Locator, label: string) => scope.getByLabel(label, { exact: true });
const nodeButton = (page: Page, name: string) => button(page, `Knoten ${name} bearbeiten`);
const nodeFields = (page: Page, name: string) => page.getByRole('region', { name: `Knoten ${name}`, exact: true });
const codeField = (page: Page) => field(page, 'Pipeline als Python-Datei');
const status = (page: Page, text: string) => page.getByRole('status').filter({ hasText: text });
const alert = (page: Page, text: string) => page.getByRole('alert').filter({ hasText: text });

async function show(page: Page, view: 'Zeichenfläche' | 'Liste' | 'Code'): Promise<void> {
    await button(page, view).click();
    await expect(button(page, view)).toHaveAttribute('aria-pressed', 'true');
}

/** The editor with a new pipeline, opened from the overview. */
async function newPipeline(page: Page): Promise<void> {
    await page.goto('/bi');
    await page.getByRole('link', { name: 'Neue Pipeline', exact: true }).click();
    await expect(page).toHaveURL(/\/bi\/new-pipeline$/);
}

/** Opens the fields of node `name`, unless they are open already. */
async function openNode(page: Page, name: string): Promise<Locator> {
    const node = nodeButton(page, name);
    await expect(node).toBeVisible();
    if ((await node.getAttribute('aria-expanded')) !== 'true') await node.click();
    const fields = nodeFields(page, name);
    await expect(fields).toBeVisible();
    return fields;
}

/** Saves a new pipeline and returns the file the platform exports for it. */
async function saveNew(page: Page, key: string): Promise<string> {
    await button(page, 'Pipeline speichern').click();
    await expect(page).toHaveURL(new RegExp(`/bi/pipelines/${key}$`));
    const response = await page.request.get(`/api/bi/pipelines/${key}/file`);
    expect(response.status(), await response.text()).toBe(200);
    const saved = (await response.json()) as { version: number; file: string };
    expect(saved.version).toBe(1);
    return saved.file;
}

/** Drags with the mouse from the middle of `from` to the middle of `to`. */
async function drag(page: Page, from: Locator, to: Locator): Promise<void> {
    await from.scrollIntoViewIfNeeded();
    const [start, end] = [await from.boundingBox(), await to.boundingBox()];
    expect(start).not.toBeNull();
    expect(end).not.toBeNull();
    await page.mouse.move(start!.x + start!.width / 2, start!.y + start!.height / 2);
    await page.mouse.down();
    await page.mouse.move(end!.x + end!.width / 2, end!.y + end!.height / 2, { steps: 8 });
    await page.mouse.up();
}

test('the canvas builds the pipeline with the mouse @PIPE-02.2:034b', async ({ browser, baseURL }, info) => {
    test.skip(info.project.name === 'phone', 'three columns do not fit on a phone: the list is tested there');
    test.slow();
    const page = await signIn(browser, baseURL, author);
    const key = newKey('draw');
    await newPipeline(page);
    await expect(button(page, 'Zeichenfläche')).toHaveAttribute('aria-pressed', 'true');
    await field(page, 'Schlüssel').fill(key);
    await field(page, 'Titel der Pipeline').fill(TITLE);
    await field(page, 'Zeitplan').selectOption('@daily');
    await field(page, 'Beschreibung der Pipeline').fill(DOC);

    const rename = async (from: string, to: string) => {
        const fields = nodeFields(page, from);
        await field(fields, 'Name des Knotens').fill(to);
        await fields.getByRole('button', { name: 'Knoten umbenennen', exact: true }).click();
        await expect(nodeButton(page, to)).toBeVisible();
        return openNode(page, to);
    };
    await button(page, 'Bronze: Knoten hinzufügen').click();
    const bronze = await rename('bronze_neu', SOURCE.name);
    await field(bronze, 'Beschreibung des Knotens').fill(SOURCE.doc);
    await field(bronze, 'Pfad der Quelle').fill(API);
    await bronze.getByRole('switch', { name: `Daten von ${OPAC}`, exact: true }).click();

    // A new node reads the open one; its edge is taken away first, so that the mouse has to draw it.
    for (const [layer, from, node] of [
        ['Silber', SOURCE.name, SILVER],
        ['Gold', SILVER.name, GOLD],
    ] as const) {
        await button(page, `${layer}: Knoten hinzufügen`).click();
        const fields = await rename(layer === 'Silber' ? 'silver_neu' : 'gold_neu', node.name);
        const reads = fields.getByRole('switch', { name: `Liest ${from}`, exact: true });
        await expect(reads).toBeChecked();
        await reads.click();
        const edge = page.locator(`[data-edge="${from}>${node.name}"]`);
        await expect(edge).toHaveCount(0);
        // A port has no accessible name: every connection can be made with the switches as well.
        await drag(page, page.locator(`[data-port="${from}"]`), page.locator(`[data-node="${node.name}"]`));
        await expect(edge).toHaveCount(1);
        const opened = await openNode(page, node.name);
        await expect(opened.getByRole('switch', { name: `Liest ${from}`, exact: true })).toBeChecked();
        await field(opened, 'Beschreibung des Knotens').fill(node.doc);
        await field(opened, 'Abfrage (SQL)').fill(node.sql);
    }
    await button(page, 'Entwurf prüfen').click();
    await expect(status(page, 'Der Entwurf ist gültig.')).toBeVisible();
    expect(await saveNew(page, key)).toBe(fileOf(key));
    await page.context().close();
});

/** Focuses a control Tab can reach; what follows is typed. */
async function focus(control: Locator): Promise<void> {
    await expect(control).toBeEnabled();
    expect(await control.evaluate((element: HTMLElement) => element.tabIndex)).toBeGreaterThanOrEqual(0);
    await control.focus();
    await expect(control).toBeFocused();
}

async function press(control: Locator, key: 'Enter' | 'Space'): Promise<void> {
    await focus(control);
    const page = control.page();
    await page.keyboard.press(key);
    // Whatever the press took away or turned off, the next Tab starts inside the editor, not at the top of the page.
    const inside = () => page.evaluate(() => document.querySelector('main')?.contains(document.activeElement) ?? false);
    await expect.poll(inside, `focus after ${key}`).toBe(true);
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    expect(await inside(), `focus after ${key}`).toBe(true);
}

/** Replaces the text of a field with the keyboard. */
async function type(control: Locator, text: string): Promise<void> {
    await focus(control);
    await control.page().keyboard.press('ControlOrMeta+A');
    await control.page().keyboard.insertText(text);
    await expect(control).toHaveValue(text);
}

test('the list builds the same pipeline with the keyboard alone @PIPE-12.1:38ef', async ({
    browser,
    baseURL,
}, info) => {
    test.slow();
    const page = await signIn(browser, baseURL, author);
    const key = newKey('list');
    await newPipeline(page);
    if (info.project.name === 'phone') {
        await expect(button(page, 'Zeichenfläche')).toHaveCount(0);
    } else {
        await press(button(page, 'Liste'), 'Enter');
    }
    await expect(button(page, 'Liste')).toHaveAttribute('aria-pressed', 'true');
    await type(field(page, 'Schlüssel'), key);
    await type(field(page, 'Titel der Pipeline'), TITLE);
    const schedule = field(page, 'Zeitplan');
    await focus(schedule);
    for (let step = 0; step < 4 && (await schedule.inputValue()) !== '@daily'; step += 1) {
        await page.keyboard.press('ArrowDown');
    }
    await expect(schedule).toHaveValue('@daily');
    await type(field(page, 'Beschreibung der Pipeline'), DOC);

    const add = async (layer: string, given: string, name: string, doc: string) => {
        await press(button(page, `${layer}: Knoten hinzufügen`), 'Enter');
        const created = nodeFields(page, given);
        await type(field(created, 'Name des Knotens'), name);
        await press(created.getByRole('button', { name: 'Knoten umbenennen', exact: true }), 'Enter');
        const node = nodeButton(page, name);
        await expect(node).toBeVisible();
        if ((await node.getAttribute('aria-expanded')) !== 'true') await press(node, 'Enter');
        const fields = nodeFields(page, name);
        await type(field(fields, 'Beschreibung des Knotens'), doc);
        return fields;
    };
    const bronze = await add('Bronze', 'bronze_neu', SOURCE.name, SOURCE.doc);
    await type(field(bronze, 'Pfad der Quelle'), API);
    const service = bronze.getByRole('switch', { name: `Daten von ${OPAC}`, exact: true });
    await press(service, 'Space');
    await expect(service).toBeChecked();

    const silver = await add('Silber', 'silver_neu', SILVER.name, SILVER.doc);
    await expect(silver.getByRole('switch', { name: `Liest ${SOURCE.name}`, exact: true })).toBeChecked();
    await type(field(silver, 'Abfrage (SQL)'), SILVER.sql);
    const gold = await add('Gold', 'gold_neu', GOLD.name, GOLD.doc);
    await expect(gold.getByRole('switch', { name: `Liest ${SILVER.name}`, exact: true })).toBeChecked();
    await type(field(gold, 'Abfrage (SQL)'), GOLD.sql);

    // A node too many is moved and deleted again: everything the canvas can do is here too (PIPE-12).
    await press(button(page, 'Silber: Knoten hinzufügen'), 'Enter');
    const up = button(page, 'Knoten silver_neu nach oben');
    await expect(button(page, 'Knoten silver_neu nach unten')).toBeDisabled();
    await press(up, 'Enter');
    await expect(up).toBeDisabled();
    await expect(button(page, `Knoten ${SILVER.name} nach unten`)).toBeDisabled();
    await press(button(page, 'Knoten silver_neu löschen'), 'Enter');
    await expect(nodeButton(page, 'silver_neu')).toHaveCount(0);

    await press(button(page, 'Entwurf prüfen'), 'Enter');
    await expect(status(page, 'Der Entwurf ist gültig.')).toBeVisible();
    expect(await saveNew(page, key)).toBe(fileOf(key));
    await page.context().close();
});

test('pasted code is the same pipeline, and nodes and code turn into each other @PIPE-01.1:69f6', async ({
    browser,
    baseURL,
}, info) => {
    test.slow();
    const page = await signIn(browser, baseURL, author);
    const key = newKey('code');
    const file = fileOf(key);
    await newPipeline(page);
    await show(page, 'Code');
    await codeField(page).fill(file);

    await show(page, info.project.name === 'phone' ? 'Liste' : 'Zeichenfläche');
    await expect(field(page, 'Titel der Pipeline')).toHaveValue(TITLE);
    for (const name of [SOURCE.name, SILVER.name, GOLD.name]) await expect(nodeButton(page, name)).toBeVisible();
    await show(page, 'Code');
    await expect(codeField(page)).toHaveValue(file);
    expect(await saveNew(page, key)).toBe(file);

    // The next version starts from the one that is shown.
    await page.goto('/bi');
    await page.locator(`a[href="/bi/pipelines/${key}"]`).click();
    await show(page, 'Code');
    await expect(codeField(page)).toHaveValue(file);
    await codeField(page).fill(fileOf(key, 'Tickets'));
    await button(page, 'Pipeline speichern').click();
    await expect(status(page, 'Gespeichert als Version 2.')).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`/bi/pipelines/${key}$`));

    // Someone else saves version 3: this draft is refused and stays.
    const token = (await page.context().cookies()).find((cookie) => cookie.name === 'XSRF-TOKEN');
    const other = await page.request.post('/api/bi/pipelines', {
        data: { file: fileOf(key, 'Fremd') },
        headers: token ? { 'x-xsrf-token': decodeURIComponent(token.value) } : {},
    });
    expect(other.status(), await other.text()).toBe(201);
    await codeField(page).fill(fileOf(key, 'Meine'));
    await button(page, 'Pipeline speichern').click();
    await expect(alert(page, 'Diese Pipeline wurde inzwischen gespeichert')).toBeVisible();
    await expect(codeField(page)).toHaveValue(fileOf(key, 'Meine'));
    const latest = await page.request.get(`/api/bi/pipelines/${key}`);
    expect(await latest.json()).toMatchObject({ version: 3, title: 'Fremd' });
    await page.context().close();
});

test('a mistake keeps the code open and names line and reason', async ({ browser, baseURL }) => {
    const page = await signIn(browser, baseURL, author);
    const broken = fileOf(newKey('fail')).replace('@source(', '@load(');
    const line = broken.split('\n').findIndex((text) => text.startsWith('@load(')) + 1;
    await newPipeline(page);
    await show(page, 'Code');
    await codeField(page).fill(broken);
    await button(page, 'Liste').click();
    const problems = alert(page, 'Der Entwurf hat noch Fehler:');
    await expect(problems).toContainText(`Zeile ${line}:`);
    await expect(problems).toContainText('@load');
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    await expect(button(page, 'Code')).toHaveAttribute('aria-pressed', 'true');
    await expect(codeField(page)).toHaveValue(broken);

    await codeField(page).fill(broken.replace('@load(', '@source('));
    await show(page, 'Liste');
    await expect(problems).toHaveCount(0);
    await expect(nodeButton(page, SOURCE.name)).toBeVisible();
    await page.context().close();
});

test('every view passes axe and shows markup in a pipeline as text @PIPE-12.2:c1ed', async ({
    browser,
    baseURL,
}, info) => {
    test.slow();
    const page = await signIn(browser, baseURL, author);
    const markup = '<img src=x>';
    const file = fileOf(newKey('look'), markup)
        .replace(DOC, `${markup} doc`)
        .replace(SILVER.doc, `${markup} node`)
        .replace("doc->>'state' AS state", `'${markup}' AS state`);
    const accessible = async () => {
        expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
        await expect(page.locator('img[src="x"]')).toHaveCount(0);
    };
    await newPipeline(page);
    await accessible();
    await show(page, 'Code');
    await codeField(page).fill(file);
    await accessible();
    for (const view of info.project.name === 'phone' ? (['Liste'] as const) : (['Zeichenfläche', 'Liste'] as const)) {
        await show(page, view);
        await expect(field(page, 'Titel der Pipeline')).toHaveValue(markup);
        const fields = await openNode(page, SILVER.name);
        await expect(field(fields, 'Beschreibung des Knotens')).toHaveValue(`${markup} node`);
        await accessible();
    }
    await page.context().close();
});

/** Saves `file` as a new pipeline through the code view. */
async function savedFile(page: Page, key: string, file: string): Promise<void> {
    await newPipeline(page);
    await show(page, 'Code');
    await codeField(page).fill(file);
    expect(await saveNew(page, key)).toBe(file);
}

/** Opens a saved pipeline with some of the page's own data changed, as another person or a linked one sees it. */
async function openAs(page: Page, key: string, props: Record<string, unknown>): Promise<void> {
    const path = `/bi/pipelines/${key}`;
    await page.route(`**${path}`, async (route) => {
        const response = await route.fetch();
        let html = await response.text();
        for (const [name, value] of Object.entries(props)) {
            const old = new RegExp(`"${name}":(true|false)`);
            expect(html).toMatch(old);
            html = html.replace(old, `"${name}":${JSON.stringify(value)}`);
        }
        await route.fulfill({ response, body: html });
    });
    await page.goto(path);
}

test('dragging a node moves it in its column, and the next press opens it', async ({ browser, baseURL }, info) => {
    test.skip(info.project.name === 'phone', 'no canvas on a phone');
    const page = await signIn(browser, baseURL, author);
    await newPipeline(page);
    for (const _ of [1, 2, 3]) await button(page, 'Bronze: Knoten hinzufügen').click();
    const order = () => page.locator('[data-node]').evaluateAll((all) => all.map((each) => each.dataset.node));
    expect(await order()).toEqual(['bronze_neu', 'bronze_neu_2', 'bronze_neu_3']);
    await nodeButton(page, 'bronze_neu_3').click();
    const box = (name: string) => page.locator(`[data-node="${name}"] button`);
    await drag(page, box('bronze_neu'), box('bronze_neu_3'));
    await expect.poll(order).not.toEqual(['bronze_neu', 'bronze_neu_2', 'bronze_neu_3']);
    expect((await order())[0]).toBe('bronze_neu_2');
    // The drag opened nothing, and a key right after it is a press of its own.
    await expect(nodeButton(page, 'bronze_neu')).toHaveAttribute('aria-expanded', 'false');
    await press(nodeButton(page, 'bronze_neu'), 'Enter');
    await expect(nodeButton(page, 'bronze_neu')).toHaveAttribute('aria-expanded', 'true');
    await page.context().close();
});

test('what is typed while the server checks or saves stays', async ({ browser, baseURL }) => {
    const page = await signIn(browser, baseURL, author);
    const key = newKey('type');
    await newPipeline(page);
    await show(page, 'Code');
    await codeField(page).fill(fileOf(key));
    /** Presses `name`, types `text` before the server answers `path`, then lets it answer. */
    const during = async (path: string, name: string, text: string) => {
        let answer = () => {};
        const typed = new Promise<void>((done) => (answer = done));
        await page.route(
            `**${path}`,
            async (route) => {
                await typed;
                await route.continue();
            },
            { times: 1 },
        );
        const sent = page.waitForRequest((request) => request.url().endsWith(path) && request.method() === 'POST');
        await button(page, name).click();
        await sent;
        await codeField(page).fill(text);
        answer();
    };
    const draft = '/api/bi/pipeline-draft';
    for (const name of ['Entwurf prüfen', 'Liste', 'Pipeline speichern']) {
        const newer = fileOf(key, `Neuer ${name}`);
        await during(draft, name, newer);
        await expect(alert(page, 'Sie haben weitergeschrieben')).toBeVisible();
        await expect(codeField(page)).toHaveValue(newer);
        await expect(button(page, 'Code')).toHaveAttribute('aria-pressed', 'true');
    }
    // The first save opens the pipeline's own address and keeps the newer text for the next version.
    await during('/api/bi/pipelines', 'Pipeline speichern', fileOf(key, 'Danach'));
    await expect(page).toHaveURL(new RegExp(`/bi/pipelines/${key}$`));
    await expect(status(page, 'Gespeichert als Version 1.')).toBeVisible();
    await expect(codeField(page)).toHaveValue(fileOf(key, 'Danach'));
    await button(page, 'Pipeline speichern').click();
    await expect(status(page, 'Gespeichert als Version 2.')).toBeVisible();
    await page.context().close();
});

test('a saved pipeline keeps its key, and a refusal names its own reason', async ({ browser, baseURL }) => {
    const page = await signIn(browser, baseURL, author);
    const [key, other] = [newKey('keep'), newKey('othr')];
    await savedFile(page, other, fileOf(other));
    await savedFile(page, key, fileOf(key));
    await codeField(page).fill(fileOf(other, 'Falsch'));
    for (const name of ['Entwurf prüfen', 'Pipeline speichern']) {
        await button(page, name).click();
        await expect(alert(page, `Der Schlüssel ${key} dieser Pipeline`)).toBeVisible();
        await expect(codeField(page)).toHaveValue(fileOf(other, 'Falsch'));
    }
    for (const each of [key, other]) {
        const latest = await page.request.get(`/api/bi/pipelines/${each}`);
        expect(await latest.json()).toMatchObject({ version: 1, title: TITLE });
    }
    // Not every 409 is somebody else's save: a full warehouse says so.
    await page.route('**/api/bi/pipelines', (route) =>
        route.fulfill({ status: 409, json: { message: 'the warehouse holds 200 pipelines' } }),
    );
    await codeField(page).fill(fileOf(key, 'Voll'));
    await button(page, 'Pipeline speichern').click();
    await expect(alert(page, 'the warehouse holds 200 pipelines')).toBeVisible();
    await page.context().close();
});

test('who may not change a pipeline reads it in every view', async ({ browser, baseURL }, info) => {
    test.slow();
    const page = await signIn(browser, baseURL, author);
    const key = newKey('read');
    await savedFile(page, key, fileOf(key));
    await openAs(page, key, { mayAuthor: false, mayPython: false });
    const drafts: string[] = [];
    page.on('request', (request) => request.url().includes('pipeline-draft') && drafts.push(request.url()));
    await expect(page.getByText('Sie dürfen diese Pipeline ansehen, aber nicht ändern.')).toBeVisible();
    const views =
        info.project.name === 'phone' ? (['Liste', 'Code'] as const) : (['Zeichenfläche', 'Liste', 'Code'] as const);
    for (const view of views) {
        await show(page, view);
        if (view === 'Code') {
            await expect(codeField(page)).toHaveValue(fileOf(key));
            await expect(codeField(page)).not.toBeEditable();
        } else {
            const fields = await openNode(page, SILVER.name);
            await expect(field(fields, 'Abfrage (SQL)')).not.toBeEditable();
            await expect(fields.getByRole('switch', { name: `Liest ${SOURCE.name}`, exact: true })).toBeDisabled();
        }
        for (const change of [
            /hinzufügen$/,
            /umbenennen$/,
            /löschen$/,
            /nach (oben|unten)$/,
            /speichern$/,
            /prüfen$/,
        ]) {
            await expect(page.getByRole('main').getByRole('button', { name: change })).toHaveCount(0);
        }
        await expect(page.locator('[data-port]')).toHaveCount(0);
        expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    }
    expect(drafts).toEqual([]);
    await page.context().close();
});

test('a pipeline from a repository is proposed, and Python nodes need their own right', async ({
    browser,
    baseURL,
}) => {
    const page = await signIn(browser, baseURL, author);
    const key = newKey('repo');
    await savedFile(page, key, fileOf(key));
    await openAs(page, key, { gitLinked: true, mayPython: false });
    await expect(button(page, 'Silber: Knoten hinzufügen')).toBeVisible();
    await expect(page.getByRole('button', { name: /Python-Knoten hinzufügen/ })).toHaveCount(0);
    await expect(button(page, 'Pipeline speichern')).toHaveCount(0);
    let proposed: unknown = null;
    await page.route(`**/api/bi/pipelines/${key}/merge-requests`, (route) => {
        proposed = route.request().postDataJSON();
        return route.fulfill({ status: 202, json: { branch: 'ulb/vorschlag' } });
    });
    await button(page, 'Merge-Request vorschlagen').click();
    await expect(status(page, 'Branch ulb/vorschlag')).toBeVisible();
    expect(proposed).toEqual({ file: fileOf(key) });
    await page.context().close();
});

test('a Python node says when its code names a node it does not read', async ({ browser, baseURL }) => {
    const page = await signIn(browser, baseURL, author);
    await newPipeline(page);
    await show(page, 'Liste');
    await button(page, 'Bronze: Knoten hinzufügen').click();
    await button(page, 'Silber: Python-Knoten hinzufügen').click();
    const fields = nodeFields(page, 'silver_neu');
    await expect(field(fields, 'Python-Code')).toHaveValue('return bronze_neu');
    const hint = fields.getByText('Der Code nennt bronze_neu');
    await expect(hint).toHaveCount(0);
    await button(page, 'Knoten bronze_neu löschen').click();
    await expect(hint).toBeVisible();
    await page.context().close();
});
