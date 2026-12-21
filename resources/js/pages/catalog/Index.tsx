import { Form } from '@inertiajs/react';
import type { ReactNode } from 'react';

import {
    entityPath,
    kindKey,
    listPath,
    shortName,
    stateLabels,
    type Facets,
    type Filter,
    type Listed,
    type SourceView,
} from '../../catalog/types';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import { uiKey } from '../../ui/registry';
import Shell from '../../shell/Shell';
import { ActionAnchor, ActionButton, ActionLink, Field } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    listing: { entities: Listed[]; facets: Facets; total: number; sources: SourceView[] };
    filter: Filter;
}

const chip = 'rounded-md border px-2 py-1';
const chipOn = `${chip} border-sky-700 font-semibold`;
const chipOff = `${chip} border-zinc-300 dark:border-zinc-600`;
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

function kindName(kind: string, fallback: string): string {
    const key = kindKey(kind);
    return key === null ? fallback : t(key);
}

/** One row of filter links: "all" and each value; the active one is marked. */
function Chips({
    name,
    label,
    values,
    filter,
    text,
}: {
    name: 'kind' | 'lifecycle';
    label: string;
    values: string[];
    filter: Filter;
    text: (value: string) => string;
}) {
    const active = filter[name];
    return (
        <nav aria-label={label} className="mb-2 flex flex-wrap items-center gap-2 text-sm">
            <span>{label}</span>
            <ActionLink
                uiId={name === 'kind' ? 'catalog.kind:all' : 'catalog.lifecycle:all'}
                label={t('catalog.all')}
                href={listPath(filter, { [name]: null })}
                aria-current={active === undefined ? 'true' : undefined}
                className={active === undefined ? chipOn : chipOff}
            />
            {values.map((value) => (
                <ActionLink
                    key={value}
                    uiId={name === 'kind' ? `catalog.kind:${uiKey(value)}` : `catalog.lifecycle:${uiKey(value)}`}
                    label={text(value)}
                    href={listPath(filter, { [name]: value })}
                    aria-current={active === value ? 'true' : undefined}
                    className={active === value ? chipOn : chipOff}
                />
            ))}
        </nav>
    );
}

/** A filter that only the list's links set (owner, system, type): shown with a link that removes it. */
function ActiveFilters({ filter }: { filter: Filter }) {
    const set = (['owner', 'part_of', 'type'] as const).filter((name) => filter[name] !== undefined);
    if (set.length === 0) return null;
    return (
        <ul aria-label={t('catalog.activeFilters')} className="mb-2 flex flex-wrap items-center gap-2 text-sm">
            {set.map((name) => (
                <li key={name} className="flex flex-wrap items-center gap-2">
                    <span>
                        {t(`catalog.filter.${name}`, {
                            value: shortName(filter[name] ?? ''),
                        })}
                    </span>
                    <ActionLink
                        uiId={`catalog.unfilter:${name}`}
                        label={t('catalog.removeFilter', {
                            value: shortName(filter[name] ?? ''),
                        })}
                        href={listPath(filter, { [name]: null })}
                        className="inline-block py-1 underline"
                    >
                        {t('catalog.remove')}
                    </ActionLink>
                </li>
            ))}
        </ul>
    );
}

function Entry({ entity, filter }: { entity: Listed; filter: Filter }) {
    return (
        <li className="flex flex-wrap items-center gap-3 rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
            <span className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700">
                {kindName(entity.kind, entity.kind_label)}
            </span>
            <ActionLink
                uiId={`catalog.open:${uiKey(entity.ref)}`}
                label={t('catalog.open', { title: entity.title })}
                href={entityPath(entity.ref)}
                className="inline-block py-1 font-semibold underline"
            >
                {entity.title}
            </ActionLink>
            {entity.description !== null && <p className="w-full">{entity.description}</p>}
            {entity.type !== null && (
                <ActionLink
                    uiId={`catalog.byType:${uiKey(entity.ref)}`}
                    label={t('catalog.filter.type', { value: entity.type })}
                    href={listPath(filter, { type: entity.type })}
                    className={`${muted} inline-block py-1 underline`}
                >
                    {t('catalog.filter.type', { value: entity.type })}
                </ActionLink>
            )}
            {entity.lifecycle !== null && <span className={muted}>{entity.lifecycle}</span>}
            {entity.owner !== null && (
                <ActionLink
                    uiId={`catalog.byOwner:${uiKey(entity.ref)}`}
                    label={t('catalog.filter.owner', { value: shortName(entity.owner) })}
                    href={listPath(filter, { owner: entity.owner })}
                    className={`${muted} inline-block py-1 underline`}
                >
                    {t('catalog.owner', { owner: shortName(entity.owner) })}
                </ActionLink>
            )}
            {entity.part_of !== null && (
                <ActionLink
                    uiId={`catalog.byPart:${uiKey(entity.ref)}`}
                    label={t('catalog.filter.part_of', {
                        value: shortName(entity.part_of),
                    })}
                    href={listPath(filter, { part_of: entity.part_of })}
                    className={`${muted} inline-block py-1 underline`}
                >
                    {t('catalog.partOf', { part: shortName(entity.part_of) })}
                </ActionLink>
            )}
            {entity.tags.length > 0 && <span className={muted}>{entity.tags.join(', ')}</span>}
            {entity.classes.length > 0 && (
                // Text, not a nested list: an entry stays one list item of the catalog's list.
                <p className={`${muted} w-full`}>
                    <span className="sr-only">{t('catalog.classes')}: </span>
                    {entity.classes
                        .map((group) => t('catalog.classValue', { label: group.label, class: group.class }))
                        .join(' · ')}
                </p>
            )}
            {entity.suspended_connections > 0 && (
                <span className="rounded border border-red-700 px-2 py-0.5 text-sm text-red-800 dark:border-red-400 dark:text-red-300">
                    {t('catalog.suspended', { count: String(entity.suspended_connections) })}
                </span>
            )}
        </li>
    );
}

// The software catalog (issue 336, CAT-02, CAT-05): Backstage entities from catalog-info.yaml, filtered by links.
export default function Index({ listing, filter }: Props) {
    const { entities, facets, total, sources } = listing;
    return (
        <Page title={t('catalog.title')}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('catalog.intro')}</p>
            <Form action="/catalog" method="get" className="mb-4 flex flex-wrap items-end gap-2">
                <label className="block text-sm">
                    {t('catalog.search')}
                    <Field
                        uiId="catalog.q"
                        label={t('catalog.search')}
                        labelled
                        name="q"
                        type="search"
                        defaultValue={filter.q ?? ''}
                        maxLength={100}
                        className={field}
                    />
                </label>
                <ActionButton
                    uiId="catalog.submit"
                    label={t('catalog.searchSubmit')}
                    type="submit"
                    className={`${primaryAction} px-4 py-2`}
                />
            </Form>
            <Chips
                name="kind"
                label={t('catalog.kinds')}
                values={facets.kinds}
                filter={filter}
                text={(kind) => kindName(kind, kind)}
            />
            <Chips
                name="lifecycle"
                label={t('catalog.lifecycles')}
                values={facets.lifecycles}
                filter={filter}
                text={(value) => value}
            />
            <ActiveFilters filter={filter} />
            <p className={`${muted} mb-2`}>
                {t('catalog.count', {
                    shown: String(entities.length),
                    total: String(total),
                })}
            </p>
            {entities.length === 0 ? (
                <p>{total === 0 ? t('catalog.empty') : t('catalog.noMatch')}</p>
            ) : (
                <ul aria-label={t('catalog.list')} className="flex flex-col gap-2">
                    {entities.map((entity) => (
                        <Entry key={entity.ref} entity={entity} filter={filter} />
                    ))}
                </ul>
            )}
            <Sources sources={sources} />
        </Page>
    );
}

/** Sources with something to say (issue 337): a file that is gone or broken, refused documents, conflicts. */
function Sources({ sources }: { sources: SourceView[] }) {
    if (sources.length === 0) return null;
    return (
        <section aria-label={t('catalog.sources')}>
            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('catalog.sources')}</h2>
            <ul className="flex flex-col gap-2">
                {sources.map((source) => (
                    <li key={source.source}>
                        {source.web_url === null ? (
                            <span className="font-mono">{source.path}</span>
                        ) : (
                            <ActionAnchor
                                uiId={`catalog.source:${uiKey(source.source)}`}
                                label={t('catalog.openProject', { path: source.path })}
                                href={source.web_url}
                                rel="noopener noreferrer"
                                className="inline-block py-1 underline"
                            >
                                {source.path}
                            </ActionAnchor>
                        )}
                        <span className={muted}> {t(stateLabels[source.state])}</span>
                        {source.state !== 'read' && source.problem !== null && (
                            <p className="font-mono text-sm">{source.problem}</p>
                        )}
                        {source.refused.length > 0 && (
                            <>
                                <p className="text-sm">{t('catalog.refused')}</p>
                                <ul className="font-mono text-sm">
                                    {source.refused.map((problem) => (
                                        <li key={problem}>{problem}</li>
                                    ))}
                                </ul>
                            </>
                        )}
                        {source.conflicts.length > 0 && (
                            <p className="text-sm">{t('catalog.conflicts', { refs: source.conflicts.join(', ') })}</p>
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
