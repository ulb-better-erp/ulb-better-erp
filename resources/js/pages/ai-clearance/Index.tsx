import type { ReactNode } from 'react';

import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';

interface Row {
    kind: string;
    /** Empty for the MCP door, which stands for every client behind it. */
    model: string;
    cleared_up_to: string;
    allowed: boolean[];
}

interface Props {
    classes: string[];
    rows: Row[];
}

const cell = 'border-b border-zinc-200 px-3 py-2 text-left dark:border-zinc-700';

/** Which AI may get what (CLS-03.14): every model against the classes this zone admits. */
export default function AiClearance({ classes, rows }: Props) {
    return (
        <Page title={t('aiClearance.title')}>
            <p className="max-w-prose text-zinc-700 dark:text-zinc-300">{t('aiClearance.intro')}</p>
            {rows.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('aiClearance.none')}</p>
            ) : (
                <table className="mt-4 border-collapse text-sm">
                    <caption className="sr-only">{t('aiClearance.caption')}</caption>
                    <thead>
                        <tr>
                            <th scope="col" className={cell}>
                                {t('aiClearance.model')}
                            </th>
                            <th scope="col" className={cell}>
                                {t('aiClearance.kind')}
                            </th>
                            <th scope="col" className={cell}>
                                {t('aiClearance.cleared')}
                            </th>
                            {classes.map((name) => (
                                <th key={name} scope="col" className={cell}>
                                    {name}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody>
                        {rows.map((row) => (
                            <tr key={`${row.kind}/${row.model}`}>
                                <th scope="row" className={`${cell} font-medium`}>
                                    {row.model || t('aiClearance.mcpDoor')}
                                </th>
                                <td className={`${cell} font-mono`}>{row.kind}</td>
                                <td className={cell}>{row.cleared_up_to}</td>
                                {row.allowed.map((allowed, index) => (
                                    <td key={classes[index]} className={cell} data-allowed={allowed}>
                                        {allowed ? t('aiClearance.allowed') : t('aiClearance.refused')}
                                    </td>
                                ))}
                            </tr>
                        ))}
                    </tbody>
                </table>
            )}
        </Page>
    );
}

AiClearance.layout = (page: ReactNode) => <Shell>{page}</Shell>;
