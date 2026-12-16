import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';

import { Driver, type UiDriver } from './actors.ts';
import { HeadlessDriver } from './headless.ts';
import { SCENARIOS, loadScenarios, runAll, runnable, writeResults } from './run.ts';
import { type Budgets, loosened, markdown, scenarioReport } from './metrics.ts';
import { fileFindings } from './file-findings.ts';
import { findings } from './findings.ts';
import type { RunResult } from './run.ts';
import { fromJournal } from './scenario.ts';

// `npm --prefix e2e run scenarios -- [--parallel N] [--repeat K] [filter]`
// `npm --prefix e2e run scenarios -- --from-journal runs/<run>/journal.jsonl --name <name> --goal "<goal>"`

const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
        parallel: { type: 'string', default: '1' },
        repeat: { type: 'string', default: '1' },
        'from-journal': { type: 'string' },
        name: { type: 'string' },
        goal: { type: 'string' },
        budgets: { type: 'string', default: new URL('../ux-budgets.json', import.meta.url).pathname },
        'check-budgets': { type: 'string' },
        findings: { type: 'string' },
        file: { type: 'boolean', default: false },
        // `headless`: no browser (okf/ai-control/headless.md); lab values and axe stay with the browser host.
        host: { type: 'string', default: 'browser' },
    },
});

const budgets = JSON.parse(readFileSync(values.budgets, 'utf8')) as Budgets;

if (values['check-budgets'] !== undefined) {
    // CI: budgets only tighten; the base file is main's version.
    const worse = loosened(JSON.parse(readFileSync(values['check-budgets'], 'utf8')) as Budgets, budgets);
    for (const line of worse) console.log(`::error::ux-budgets.json loosened ${line}; loosening needs the owner`);
    process.exitCode = worse.length === 0 ? 0 : 1;
} else if (values.findings !== undefined) {
    // `--findings runs/<run>`: the findings of a finished run; `--file` creates or updates issues.
    const dir = values.findings;
    const results = JSON.parse(readFileSync(join(dir, 'result.json'), 'utf8')) as RunResult[];
    const reports = JSON.parse(readFileSync(join(dir, 'report.json'), 'utf8')) as Parameters<typeof findings>[0];
    const found = findings(reports, results);
    for (const finding of found) console.log(`${finding.fingerprint} ${finding.title}`);
    if (values.file) for (const line of fileFindings(found, dir.split('/').filter(Boolean).at(-1)!)) console.log(line);
    else console.log(`${found.length} findings; --file creates or updates the issues`);
} else if (values['from-journal'] !== undefined) {
    if (values.name === undefined || values.goal === undefined)
        throw new Error('--from-journal needs --name and --goal');
    const scenario = fromJournal(readFileSync(values['from-journal'], 'utf8'), values.name, values.goal);
    const file = join(SCENARIOS, `${scenario.name}.json`);
    writeFileSync(file, `${JSON.stringify(scenario, null, 4)}\n`);
    console.log(`wrote ${file}`);
} else {
    const scenarios = runnable(loadScenarios(positionals[0] ?? ''));
    const runId = `scenarios-${new Date().toISOString().replace(/[:.]/g, '-')}`;
    const driver: UiDriver =
        values.host === 'headless' ? new HeadlessDriver(undefined, runId) : new Driver(undefined, runId);
    try {
        const results = await runAll(driver, scenarios, Number(values.parallel), Number(values.repeat));
        const dir = dirname(driver.journal);
        const file = writeResults(dir, results);
        const failed = results.filter((result) => !result.success);
        const reports = scenarios.map((scenario) =>
            scenarioReport(
                scenario,
                results.filter((result) => result.scenario === scenario.name),
                budgets,
            ),
        );
        writeFileSync(join(dir, 'report.json'), `${JSON.stringify(reports, null, 2)}\n`);
        writeFileSync(join(dir, 'report.md'), markdown(reports, budgets));
        const breaches = reports.flatMap((report) => report.breaches.map((breach) => `${report.scenario}: ${breach}`));
        for (const breach of breaches) console.log(`budget broken: ${breach}`);
        for (const result of results) {
            const last = result.steps.at(-1);
            console.log(
                `${result.success ? 'ok  ' : 'FAIL'} ${result.scenario} #${result.run} ${Math.round(result.ms)} ms${last?.failure ? `: ${last.failure}` : ''}`,
            );
        }
        console.log(
            `${results.length - failed.length}/${results.length} runs succeeded; ${file}; ${join(dir, 'report.md')}`,
        );
        process.exitCode = failed.length === 0 && breaches.length === 0 ? 0 : 1;
    } finally {
        await driver.shutdown();
    }
}
