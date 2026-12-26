import type { ReactNode } from 'react';

import { t } from '../../i18n';
import { checkInText, keyResultText, type Overview } from '../../okr/types';
import Views from '../../okr/Views';
import RefText from '../../references/RefText';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';

interface Props {
    overview: Overview;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const cell = 'border-b border-zinc-200 px-2 py-1 align-top dark:border-zinc-700';

// The central check-in report (issue 99, STR-08): per key result the team's latest value, its change and note.
export default function CheckIns({ overview }: Props) {
    const units = overview.units.filter((unit) =>
        unit.objectives.some((objective) => objective.key_results.length > 0),
    );
    const results = units.flatMap((unit) => unit.objectives.flatMap((objective) => objective.key_results));
    const due = results.filter((result) => result.stale).length;
    return (
        <Page title={t('okr.view.report')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('okr.report.intro')}</p>
            <Views view="report" period={overview.period} />
            <h2 className="mt-4 text-xl font-semibold">{overview.label}</h2>
            {results.length === 0 ? (
                <p className="mt-2 max-w-prose">{t('okr.report.none')}</p>
            ) : (
                <p className="mt-2">{t('okr.report.due', { count: String(due), total: String(results.length) })}</p>
            )}
            {units.map((unit) => (
                <section key={unit.id} aria-labelledby={`okr-report-${unit.id}`} className="mt-6">
                    <h3 id={`okr-report-${unit.id}`} className="text-lg font-semibold">
                        {unit.name} <span className={muted}>({unit.kind})</span>
                    </h3>
                    <div className="overflow-x-auto" tabIndex={0}>
                        <table className="mt-2 w-full text-left text-sm">
                            <thead>
                                <tr>
                                    <th scope="col" className={cell}>
                                        {t('okr.objectiveColumn')}
                                    </th>
                                    <th scope="col" className={cell}>
                                        {t('okr.resultTitle')}
                                    </th>
                                    <th scope="col" className={cell}>
                                        {t('okr.stateColumn')}
                                    </th>
                                    <th scope="col" className={cell}>
                                        {t('okr.checkInColumn')}
                                    </th>
                                    <th scope="col" className={cell}>
                                        {t('okr.checkInNote')}
                                    </th>
                                </tr>
                            </thead>
                            <tbody>
                                {unit.objectives.flatMap((objective) =>
                                    objective.key_results.map((result) => (
                                        <tr key={result.id}>
                                            <td className={cell}>
                                                <RefText text={`${objective.reference} ${objective.title}`} />
                                            </td>
                                            <td className={cell}>{result.title}</td>
                                            <td className={cell}>
                                                {keyResultText(result)}
                                                <br />
                                                <span className={muted}>
                                                    {t('okr.progress', { percent: String(result.progress) })}
                                                </span>
                                            </td>
                                            <td className={cell}>
                                                {checkInText(result)}
                                                {result.stale && (
                                                    <>
                                                        <br />
                                                        <strong>{t('okr.report.stale')}</strong>
                                                    </>
                                                )}
                                                <br />
                                                <span className={muted}>
                                                    {t('okr.report.count', { count: String(result.check_ins) })}
                                                </span>
                                            </td>
                                            <td className={`${cell} whitespace-pre-line`}>{result.note}</td>
                                        </tr>
                                    )),
                                )}
                            </tbody>
                        </table>
                    </div>
                </section>
            ))}
        </Page>
    );
}

CheckIns.layout = (page: ReactNode) => <Shell>{page}</Shell>;
