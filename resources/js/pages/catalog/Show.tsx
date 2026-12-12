import { Fragment, type ReactNode } from 'react';

import {
    entityPath,
    kindKey,
    listPath,
    relationLabels,
    shortName,
    type Detail,
    type Relation,
    type RelationView,
} from '../../catalog/types';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import { uiKey } from '../../ui/registry';
import Shell from '../../shell/Shell';
import { ActionAnchor, ActionLink } from '../../ui/controls';

interface Props {
    entity: Detail;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const linkClass = 'inline-block py-1 underline';

/** The relations grouped by type, in the order Backstage lists its relation types. */
function grouped(relations: RelationView[]): [Relation, RelationView[]][] {
    const order = Object.keys(relationLabels) as Relation[];
    return order
        .map((relation): [Relation, RelationView[]] => [
            relation,
            relations.filter((view) => view.relation === relation),
        ])
        .filter(([, views]) => views.length > 0);
}

function Pairs({ label, pairs }: { label: string; pairs: [string, string][] }) {
    if (pairs.length === 0) return null;
    return (
        <>
            <h2 className="mt-6 mb-2 text-lg font-semibold">{label}</h2>
            <dl className="mb-6 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
                {pairs.map(([key, value]) => (
                    <Fragment key={key}>
                        <dt className="font-mono">{key}</dt>
                        <dd className="break-words">{value}</dd>
                    </Fragment>
                ))}
            </dl>
        </>
    );
}

function Relations({ entity }: { entity: Detail }) {
    const groups = grouped(entity.relations);
    return (
        <>
            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('catalog.relations')}</h2>
            {groups.length === 0 ? (
                <p>{t('catalog.noRelations')}</p>
            ) : (
                groups.map(([relation, views]) => (
                    <section key={relation} aria-label={t(relationLabels[relation])} className="mb-2">
                        <h3 className="font-semibold">{t(relationLabels[relation])}</h3>
                        <ul className="flex flex-col gap-2">
                            {views.map((view) => (
                                <li key={view.target} className="flex flex-wrap items-center gap-2">
                                    {view.title === null ? (
                                        <>
                                            <span className="font-mono">{view.target}</span>
                                            <span className={muted}>{t('catalog.notInCatalog')}</span>
                                        </>
                                    ) : (
                                        <ActionLink
                                            uiId={`catalog.relation:${uiKey(`${relation} ${view.target}`)}`}
                                            label={t('catalog.open', { title: view.title })}
                                            href={entityPath(view.target)}
                                            className={linkClass}
                                        >
                                            {view.title}
                                        </ActionLink>
                                    )}
                                </li>
                            ))}
                        </ul>
                    </section>
                ))
            )}
        </>
    );
}

// One catalog entity (issue 336): fields, relations from both ends, links and its catalog-info.yaml.
export default function Show({ entity }: Props) {
    const kind = kindKey(entity.kind);
    return (
        <Page title={entity.title}>
            <p className="mb-4">
                <ActionLink uiId="catalog.back" label={t('catalog.back')} href="/catalog" className={linkClass} />
            </p>
            {entity.description !== null && (
                <p className="mb-4 max-w-prose whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">
                    {entity.description}
                </p>
            )}
            <dl className="mb-6 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
                <dt>{t('catalog.field.kind')}</dt>
                <dd>{kind === null ? entity.kind_label : t(kind)}</dd>
                <dt>{t('catalog.field.ref')}</dt>
                <dd className="font-mono">{entity.ref}</dd>
                {entity.type !== null && (
                    <>
                        <dt>{t('catalog.field.type')}</dt>
                        <dd>{entity.type}</dd>
                    </>
                )}
                {entity.lifecycle !== null && (
                    <>
                        <dt>{t('catalog.field.lifecycle')}</dt>
                        <dd>{entity.lifecycle}</dd>
                    </>
                )}
                {entity.owner !== null && (
                    <>
                        <dt>{t('catalog.field.owner')}</dt>
                        <dd>
                            <ActionLink
                                uiId="catalog.owner"
                                label={t('catalog.filter.owner', {
                                    value: shortName(entity.owner),
                                })}
                                href={listPath({ owner: entity.owner })}
                                className={linkClass}
                            >
                                {shortName(entity.owner)}
                            </ActionLink>
                        </dd>
                    </>
                )}
                {entity.tags.length > 0 && (
                    <>
                        <dt>{t('catalog.field.tags')}</dt>
                        <dd>{entity.tags.join(', ')}</dd>
                    </>
                )}
            </dl>

            {entity.links.length > 0 && (
                <>
                    <h2 className="mt-6 mb-2 text-lg font-semibold">{t('catalog.links')}</h2>
                    <ul className="flex flex-col gap-2">
                        {entity.links.map((link) => (
                            <li key={link.url}>
                                <ActionAnchor
                                    uiId={`catalog.link:${uiKey(link.url)}`}
                                    label={link.title}
                                    href={link.url}
                                    rel="noopener noreferrer"
                                    className={linkClass}
                                >
                                    {link.title}
                                </ActionAnchor>
                            </li>
                        ))}
                    </ul>
                </>
            )}
            {entity.other_links.length > 0 && (
                <p className={`${muted} mt-2`}>{t('catalog.otherLinks', { links: entity.other_links.join(', ') })}</p>
            )}

            <Relations entity={entity} />
            <Pairs label={t('catalog.annotations')} pairs={entity.annotations} />
            <Pairs label={t('catalog.labels')} pairs={entity.labels} />

            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('catalog.yaml')}</h2>
            {entity.not_shown.length > 0 && (
                <p className={`${muted} mb-2`}>{t('catalog.notShown', { fields: entity.not_shown.join(', ') })}</p>
            )}
            <pre className="whitespace-pre-wrap rounded-md border border-zinc-300 p-3 text-sm dark:border-zinc-700">
                {entity.yaml}
            </pre>
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
