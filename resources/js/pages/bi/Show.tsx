import { Form } from '@inertiajs/react';
import type { ReactNode } from 'react';

import type { Spec, TileAnswer } from '../../bi/builder';
import Tiles from '../../bi/Tiles';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Field } from '../../ui/controls';
import { uiKey } from '../../ui/registry';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    dashboard: {
        id: number;
        space_id: number;
        title: string;
        latest: number;
        spec: Spec;
        may_edit: boolean;
        certified: boolean;
    };
    tiles: TileAnswer[];
    chosen: Record<string, string>;
}

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

// One dashboard (issue 414, BI-07): its filters on top, its tiles drawn from the rows the server bound.
export default function Show({ dashboard, tiles, chosen }: Props) {
    const filters = dashboard.spec.filters ?? [];
    return (
        <Page title={dashboard.title}>
            <p className="mb-4 flex flex-wrap gap-3 text-sm">
                <ActionLink uiId="bi.back" label={t('bi.back')} href="/bi" className="inline-block py-1 underline" />
                <span className="py-1 text-zinc-600 dark:text-zinc-400">
                    {t('bi.version', { number: String(dashboard.latest) })}
                </span>
                {dashboard.may_edit && !dashboard.certified && (
                    <ActionLink
                        uiId="bi.edit"
                        label={t('bi.edit')}
                        href={`/bi/builder?dashboard=${dashboard.id}`}
                        className="inline-block py-1 underline"
                    />
                )}
                {dashboard.may_edit && dashboard.certified && (
                    <ActionLink
                        uiId="bi.copy"
                        label={t('bi.copy')}
                        href={`/bi/builder?copy=${dashboard.id}&space=${dashboard.space_id}`}
                        className="inline-block py-1 underline"
                    />
                )}
            </p>
            {dashboard.certified && <p className="mb-4 max-w-prose text-sm">{t('bi.certifiedNote')}</p>}
            {filters.length > 0 && (
                <Form
                    action={`/bi/dashboards/${dashboard.id}`}
                    method="get"
                    aria-label={t('bi.filters')}
                    className="mb-4 flex flex-wrap items-end gap-2"
                >
                    {filters.map((filter) => (
                        <label key={filter.dimension} className="block text-sm">
                            {t('bi.filterValue', { dimension: filter.dimension.split('.').pop() ?? '' })}
                            <Field
                                uiId={`bi.filter:${uiKey(filter.dimension)}`}
                                label={t('bi.filterValue', { dimension: filter.dimension.split('.').pop() ?? '' })}
                                labelled
                                name={filter.dimension}
                                type="search"
                                maxLength={200}
                                defaultValue={chosen[filter.dimension] ?? ''}
                                className={field}
                            />
                        </label>
                    ))}
                    <ActionButton
                        uiId="bi.applyFilters"
                        label={t('bi.applyFilters')}
                        type="submit"
                        className={`${primaryAction} px-4 py-2`}
                    />
                </Form>
            )}
            <Tiles tiles={dashboard.spec.tiles} answers={tiles} />
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
