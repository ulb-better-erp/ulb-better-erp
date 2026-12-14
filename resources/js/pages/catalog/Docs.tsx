import type { ReactNode } from 'react';

import {
    anchorId,
    docsPath,
    hrefOf,
    holds,
    picturePath,
    shifted,
    textOf,
    type DocNode,
    type DocsView,
    type Element,
    type NavItem,
} from '../../catalog/docs';
import { entityPath, type Summary } from '../../catalog/types';
import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionAnchor, ActionLink } from '../../ui/controls';
import { uiKey } from '../../ui/registry';

interface Props {
    entity: Summary;
    docs: DocsView;
}

const linkClass = 'inline-block py-1 underline';
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const cell = 'border border-zinc-300 px-2 py-1 text-left dark:border-zinc-700';

/** Classes per element; what is missing keeps the browser's own look (em, strong, del, code). */
const classes: Partial<Record<Element['tag'], string>> = {
    p: 'mb-4',
    h2: 'mt-6 mb-2 text-lg font-semibold',
    h3: 'mt-4 mb-2 font-semibold',
    h4: 'mt-4 mb-2 font-semibold',
    h5: 'mt-4 mb-2 font-semibold',
    h6: 'mt-4 mb-2 font-semibold',
    blockquote: 'mb-4 border-l pl-6',
    pre: 'mb-4 whitespace-pre-wrap rounded-md border border-zinc-300 p-3 text-sm dark:border-zinc-700',
    ul: 'mb-4 list-disc pl-6',
    ol: 'mb-4 list-decimal pl-6',
    table: 'mb-4 text-sm',
    th: cell,
    td: cell,
    hr: 'mb-4',
};

function Nodes({ reference, nodes }: { reference: string; nodes: DocNode[] }) {
    return nodes.map((node, index) =>
        typeof node === 'string' ? node : <Node key={index} reference={reference} element={node} />,
    );
}

/** A link of a docs page: pages of the same docs stay in the app, the rest is a full page load. */
function DocLink({ reference, element }: { reference: string; element: Element }) {
    const children = <Nodes reference={reference} nodes={element.children} />;
    if (element.target === undefined) return <span>{children}</span>;
    const { href, inside } = hrefOf(reference, element.target);
    const label = textOf(element.children).trim() || href;
    const uiId = `catalog.docLink:${uiKey(href)}`;
    if (inside) {
        return (
            <ActionLink uiId={uiId} label={label} href={href} className="underline">
                {children}
            </ActionLink>
        );
    }
    const external = element.target.kind === 'web';
    return (
        <ActionAnchor
            uiId={uiId}
            label={label}
            href={href}
            rel={external ? 'noopener noreferrer' : undefined}
            className="underline"
        >
            {children}
        </ActionAnchor>
    );
}

/** One element; the tag comes from the server's closed list, so nothing else can appear. */
function Node({ reference, element }: { reference: string; element: Element }) {
    if (element.tag === 'a') return <DocLink reference={reference} element={element} />;
    if (element.tag === 'img') {
        if (element.image === undefined) return null;
        return <img src={picturePath(reference, element.image)} alt={element.alt ?? ''} loading="lazy" />;
    }
    if (element.tag === 'hr' || element.tag === 'br') {
        const Empty = element.tag;
        return <Empty className={classes[element.tag]} />;
    }
    const Tag = shifted(element.tag) as Exclude<Element['tag'], 'a' | 'img' | 'hr' | 'br'>;
    return (
        <Tag id={element.id === undefined ? undefined : anchorId(element.id)} className={classes[Tag]}>
            <Nodes reference={reference} nodes={element.children} />
        </Tag>
    );
}

function NavList({ reference, items, current }: { reference: string; items: NavItem[]; current: string }) {
    return (
        <ul className="flex flex-col gap-1">
            {items.map((item, index) => (
                <li key={index}>
                    {item.kind === 'page' && (
                        <ActionLink
                            uiId={`catalog.docNav:${uiKey(item.path)}`}
                            label={item.title}
                            href={docsPath(reference, item.path)}
                            aria-current={item.path === current ? 'page' : undefined}
                            className={item.path === current ? `${linkClass} font-semibold` : linkClass}
                        >
                            {item.title}
                        </ActionLink>
                    )}
                    {item.kind === 'link' && (
                        <ActionAnchor
                            uiId={`catalog.docNav:${uiKey(item.url)}`}
                            label={item.title}
                            href={item.url}
                            rel="noopener noreferrer"
                            className={linkClass}
                        >
                            {item.title}
                        </ActionAnchor>
                    )}
                    {item.kind === 'section' && (
                        <>
                            <span className={holds(item, current) ? 'font-semibold' : undefined}>{item.title}</span>
                            <div className="border-l pl-6">
                                <NavList reference={reference} items={item.items} current={current} />
                            </div>
                        </>
                    )}
                </li>
            ))}
        </ul>
    );
}

function Back({ entity }: { entity: Summary }) {
    return (
        <p className="mb-4">
            <ActionLink
                uiId="catalog.docsBack"
                label={t('catalog.docs.back', { title: entity.title })}
                href={entityPath(entity.ref)}
                className={linkClass}
            />
        </p>
    );
}

// The docs of a catalog entity (issue 340): Markdown read from its GitLab project, rendered from the
// server's closed element list, or a link to a site built elsewhere.
export default function Docs({ entity, docs }: Props) {
    if (docs.kind === 'link') {
        return (
            <Page title={t('catalog.docs.title', { title: entity.title })}>
                <Back entity={entity} />
                <p className="mb-4 max-w-prose">{t('catalog.docs.elsewhere')}</p>
                <ActionAnchor
                    uiId="catalog.docsSite"
                    label={t('catalog.docs.openSite', { address: docs.url })}
                    href={docs.url}
                    rel="noopener noreferrer"
                    className={linkClass}
                />
            </Page>
        );
    }
    const { site, page, stale } = docs;
    return (
        <Page title={page.title}>
            <Back entity={entity} />
            {stale && <p className="mb-4 max-w-prose">{t('catalog.docs.stale')}</p>}
            {site.problems.length > 0 && (
                <p className={`${muted} mb-4`}>{t('catalog.docs.problems', { problems: site.problems.join('; ') })}</p>
            )}
            <div className="flex flex-wrap gap-3">
                {site.nav.length > 0 && (
                    <nav aria-label={t('catalog.docs.nav', { site: site.name })} className="shrink-0">
                        <p className="mb-2 font-semibold">{site.name}</p>
                        <NavList reference={entity.ref} items={site.nav} current={page.path} />
                    </nav>
                )}
                <article className="min-w-0 max-w-prose flex-1">
                    <Nodes reference={entity.ref} nodes={page.nodes} />
                </article>
            </div>
        </Page>
    );
}

Docs.layout = (page: ReactNode) => <Shell>{page}</Shell>;
