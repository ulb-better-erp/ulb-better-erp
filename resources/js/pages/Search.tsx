import type { ReactNode } from 'react';

import { t } from '../i18n';
import type { SearchGroup } from '../shell/palette';
import ClassBadge from '../references/ClassBadge';
import Page from '../shell/Page';
import Shell from '../shell/Shell';
import { ActionLink } from '../ui/controls';
import { uiKey } from '../ui/registry';

/** The search of the top bar: the records whose title contains the term, as the command palette lists them (#285, G4). */
export default function Search({ query, groups }: { query: string; groups: SearchGroup[] }) {
    return (
        <Page title={t('search.title')}>
            {groups.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">
                    {query === '' ? t('search.prompt') : t('search.noHits', { query })}
                </p>
            ) : (
                <>
                    <p className="text-zinc-700 dark:text-zinc-300">{t('search.hits', { query })}</p>
                    {groups.map((group) => (
                        <section
                            key={group.group}
                            aria-labelledby={`hits-${uiKey(group.group)}`}
                            className="mt-3 flex flex-col gap-1"
                        >
                            <h2 id={`hits-${uiKey(group.group)}`} className="text-lg font-semibold">
                                {group.group}
                            </h2>
                            <ul className="flex flex-col gap-1">
                                {group.hits.map((hit) => (
                                    <li key={hit.href}>
                                        <ActionLink
                                            uiId={`search.hit:${uiKey(hit.href)}`}
                                            label={hit.title}
                                            href={hit.href}
                                            className="inline-block py-1 underline"
                                        />
                                        {hit.class != null && (
                                            <>
                                                {' '}
                                                <ClassBadge value={hit.class} />
                                            </>
                                        )}
                                    </li>
                                ))}
                            </ul>
                        </section>
                    ))}
                </>
            )}
        </Page>
    );
}

Search.layout = (page: ReactNode) => <Shell>{page}</Shell>;
