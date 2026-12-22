import type { ReactNode } from 'react';

import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionLink } from '../../ui/controls';

interface Summary {
    id: number;
    space_id: number;
    title: string;
    latest: number;
    certified: boolean;
}

interface Props {
    dashboards: Summary[];
    editableSpaces: { id: number; name: string }[];
}

// The dashboards a person sees (issue 414, BI-07): each lies in a space and shows only with every model it uses.
export default function Index({ dashboards, editableSpaces: spaces }: Props) {
    return (
        <Page title={t('bi.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('bi.intro')}</p>
            {spaces.length > 0 && (
                <ul className="mb-4 flex flex-wrap gap-2 text-sm">
                    {spaces.map((space) => (
                        <li key={space.id}>
                            <ActionLink
                                uiId={`bi.new:${space.id}`}
                                label={t('bi.newIn', { space: space.name })}
                                href={`/bi/builder?space=${space.id}`}
                                className="inline-block py-1 underline"
                            />
                        </li>
                    ))}
                </ul>
            )}
            {dashboards.length === 0 ? (
                <p>{t('bi.none')}</p>
            ) : (
                <ul className="space-y-2">
                    {dashboards.map((dashboard) => (
                        <li key={dashboard.id} className="flex flex-wrap items-center gap-3">
                            <ActionLink
                                uiId={`bi.open:${dashboard.id}`}
                                label={t('bi.open', { title: dashboard.title })}
                                href={`/bi/dashboards/${dashboard.id}`}
                                className="inline-block py-1 font-semibold underline"
                            >
                                {dashboard.title}
                            </ActionLink>
                            <span className="text-sm text-zinc-600 dark:text-zinc-400">
                                {t('bi.version', { number: String(dashboard.latest) })}
                            </span>
                            {dashboard.certified && (
                                <span className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700">
                                    {t('bi.certified')}
                                </span>
                            )}
                        </li>
                    ))}
                </ul>
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
