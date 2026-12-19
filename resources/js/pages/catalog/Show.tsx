import { Fragment, type ReactNode } from 'react';

import {
    entityPath,
    kindKey,
    listPath,
    relationLabels,
    orphanText,
    shortName,
    stateLabels,
    type Detail,
    type Relation,
    type RelationView,
    type Choices,
    type Shown,
} from '../../catalog/types';
import { docsPath } from '../../catalog/docs';
import Meta from '../../catalog/Meta';
import { ChangeEditor, Changes } from '../../catalog/Change';
import type { ChangeForm } from '../../catalog/change';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import { uiKey } from '../../ui/registry';
import Shell from '../../shell/Shell';
import { ActionAnchor, ActionLink } from '../../ui/controls';

interface Props {
    entity: Shown;
    /** What the edit form offers; only for who may edit (issue 338). */
    choices: Choices | null;
    /** The change form; only for who may ask for a change (issue 339). */
    change_form: ChangeForm | null;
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

/** Why the entity is an orphan, and which other sources describe it too (issue 337). */
function Notices({ entity }: { entity: Shown }) {
    const origin = entity.origin;
    const why = origin === null ? null : orphanText(origin.state);
    return (
        <>
            {entity.orphan && why !== null && (
                <div className="mb-4 max-w-prose rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
                    <p>{t(why)}</p>
                    {origin !== null && origin.problem !== null && (
                        <p className="font-mono text-sm">{origin.problem}</p>
                    )}
                </div>
            )}
            {entity.connections
                .filter((connection) => connection.state === 'suspended')
                .map((connection) => (
                    <p
                        key={connection.kind}
                        className="mb-4 max-w-prose rounded-md border border-red-700 p-3 text-red-800 dark:border-red-400 dark:text-red-300"
                    >
                        {t('catalog.connectionSuspended', {
                            kind: connection.kind,
                            reason: connection.reason ?? '',
                        })}
                    </p>
                ))}
            {entity.conflicts_with.length > 0 && (
                <p className="mb-4 max-w-prose">
                    {t('catalog.conflictsWith', { paths: entity.conflicts_with.join(', ') })}
                </p>
            )}
        </>
    );
}

/** Where the entity was read (issue 337): the project, its team and state, the file in GitLab. */
function Origin({ entity }: { entity: Shown }) {
    const origin = entity.origin;
    return (
        <>
            {origin !== null && (
                <>
                    <h2 className="mt-6 mb-2 text-lg font-semibold">{t('catalog.origin')}</h2>
                    <dl className="mb-2 grid max-w-md grid-cols-[auto_1fr] gap-x-3 text-sm">
                        <dt>{t('catalog.source')}</dt>
                        <dd>
                            {origin.web_url === null ? (
                                <span className="font-mono">{origin.path}</span>
                            ) : (
                                <ActionAnchor
                                    uiId="catalog.project"
                                    label={t('catalog.openProject', { path: origin.path })}
                                    href={origin.web_url}
                                    rel="noopener noreferrer"
                                    className={linkClass}
                                >
                                    {origin.path}
                                </ActionAnchor>
                            )}
                        </dd>
                        {origin.team !== null && (
                            <>
                                <dt>{t('catalog.team')}</dt>
                                <dd>{origin.team}</dd>
                            </>
                        )}
                        <dt>{t('catalog.state')}</dt>
                        <dd>{t(stateLabels[origin.state])}</dd>
                    </dl>
                </>
            )}
            <FileLinks entity={entity} />
        </>
    );
}

function FileLinks({ entity }: { entity: Detail }) {
    if (entity.file_url === null && entity.edit_url === null) return null;
    return (
        <ul className="flex flex-col gap-2">
            {entity.file_url !== null && (
                <li>
                    <ActionAnchor
                        uiId="catalog.file"
                        label={t('catalog.viewFile')}
                        href={entity.file_url}
                        rel="noopener noreferrer"
                        className={linkClass}
                    />
                </li>
            )}
            {entity.edit_url !== null && (
                <li>
                    <ActionAnchor
                        uiId="catalog.edit"
                        label={t('catalog.editFile')}
                        href={entity.edit_url}
                        rel="noopener noreferrer"
                        className={linkClass}
                    />
                </li>
            )}
        </ul>
    );
}

// One catalog entity (issue 336): fields, relations from both ends, links and its catalog-info.yaml.
export default function Show({ entity, choices, change_form }: Props) {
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
            <Notices entity={entity} />
            {entity.has_docs && (
                <p className="mb-4">
                    <ActionLink
                        uiId="catalog.docs"
                        label={t('catalog.docs.open')}
                        href={docsPath(entity.ref)}
                        className={linkClass}
                    />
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

            <Meta reference={entity.ref} meta={entity.meta} choices={choices} />
            <Origin entity={entity} />
            <Changes changes={entity.changes} />
            {change_form !== null && <ChangeEditor reference={entity.ref} form={change_form} />}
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
