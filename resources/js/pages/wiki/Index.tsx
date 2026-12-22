import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { CommandError, command } from '../../http/command';
import { t, type TextKey } from '../../i18n';
import ClassBadge, { type ClassView } from '../../references/ClassBadge';
import AiHelp from '../../references/AiHelp';
import ClassProposal from '../../references/ClassProposal';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { AttachForm, type AttachedFile, FileList } from '../../files/Attached';
import { ActionAnchor, ActionButton, ActionLink, Alert, Field, Select, TextArea } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';
import { fieldOf, linksPath, pageFilesPath, pagesPath, wikiPath } from '../../wiki/paths';

type SyncState = 'pending' | 'synced' | 'failed';

interface Summary {
    id: number;
    title: string;
    slug: string | null;
    sync_state: SyncState;
    version: number;
    /** Its confidentiality class (CLS-02.14). */
    class: string;
}

interface Current {
    id: number;
    title: string;
    slug: string | null;
    content: string;
    version: number;
    sync_state: SyncState;
    web_url: string | null;
    /** Its confidentiality class (CLS-02.13). */
    class: ClassView;
}

interface Props {
    space: { id: number; name: string; class: string };
    wiki: {
        gitlab: { group_path: string; web_url: string | null } | null;
        can_edit: boolean;
        pages: Summary[];
    };
    current: Current | null;
    limits: { title: number; content: number };
    /** Beside the open page (issue 36): its work items and files. */
    links: Links | null;
    /** The work items of the space's team the page could link, for who may link. */
    candidates: { number: number; title: string }[];
    may_attach: boolean;
    max_upload: number;
}

interface Links {
    work_items: boolean;
    items: { id: string; number: number; title: string; url: string; files: AttachedFile[] }[];
    files: AttachedFile[] | null;
}

const input =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

const stateLabel: Record<SyncState, TextKey> = {
    pending: 'wiki.state.pending',
    synced: 'wiki.state.synced',
    failed: 'wiki.state.failed',
};

function failure(error: unknown): string {
    if (error instanceof CommandError && error.status === 409) return t('wiki.conflict');
    return t('wiki.failed', { message: (error as Error).message });
}

interface FormProps {
    spaceId: number;
    page: Current | null;
    limits: Props['limits'];
}

/** Writes a new page, or changes `page` on the version it shows. */
function PageForm({ spaceId, page, limits }: FormProps) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [saved, setSaved] = useState(false);
    const key = page === null ? 'new' : page.id.toString();

    async function save(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const element = event.currentTarget;
        const form = new FormData(element);
        const body = { title: fieldOf(form, 'title'), content: fieldOf(form, 'content') };
        setBusy(true);
        setError(null);
        setSaved(false);
        try {
            if (page === null) {
                const created = (await command('POST', pagesPath(spaceId), body)) as { id: number };
                element.reset();
                router.visit(wikiPath(spaceId, created.id));
            } else {
                await command('PATCH', pagesPath(spaceId, page.id), { ...body, version: page.version });
                setSaved(true);
                router.reload();
            }
        } catch (error) {
            setError(failure(error));
        }
        setBusy(false);
    }

    return (
        <form onSubmit={(event) => void save(event)} className="flex max-w-2xl flex-col gap-3">
            <label className="block text-sm">
                {t('wiki.pageTitle')}
                <Field
                    uiId={`wiki.title:${key}`}
                    label={t('wiki.pageTitle')}
                    labelled
                    name="title"
                    defaultValue={page?.title ?? ''}
                    maxLength={limits.title}
                    required
                    className={input}
                />
            </label>
            <label className="block text-sm">
                {t('wiki.content')}
                <TextArea
                    uiId={`wiki.content:${key}`}
                    label={t('wiki.content')}
                    labelled
                    name="content"
                    defaultValue={page?.content ?? ''}
                    rows={page === null ? 5 : 12}
                    className={input}
                />
            </label>
            {error !== null && <Alert>{error}</Alert>}
            {saved && <p role="status">{t('wiki.saved')}</p>}
            <ActionButton
                uiId={`wiki.save:${key}`}
                label={page === null ? t('wiki.create') : t('wiki.save')}
                type="submit"
                disabledReason={busy ? t('ui.busy') : null}
                className={`${primaryAction} self-start px-4 py-2`}
            />
        </form>
    );
}

interface BesideProps {
    spaceId: number;
    pageId: number;
    links: Links;
    candidates: Props['candidates'];
    canEdit: boolean;
    mayAttach: boolean;
    maxUpload: number;
}

/** The work items a page documents and the page's files (issue 36): one level deep, each side's own files. */
function Beside({ spaceId, pageId, links, candidates, canEdit, mayAttach, maxUpload }: BesideProps) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    async function run(method: 'POST' | 'DELETE', path: string, body?: Record<string, unknown>) {
        setBusy(true);
        setError(null);
        try {
            await command(method, path, body);
            router.reload({ only: ['links', 'candidates'] });
        } catch (error) {
            setError(t('wiki.failed', { message: (error as Error).message }));
        }
        setBusy(false);
    }

    function link(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const number = Number(fieldOf(new FormData(event.currentTarget), 'work_item'));
        void run('POST', linksPath(spaceId, pageId), { work_item_id: number });
    }

    return (
        <div className="mb-6 flex flex-wrap gap-3">
            <section
                aria-labelledby="wiki-items"
                className="grow rounded-md border border-zinc-300 p-2 dark:border-zinc-700"
            >
                <h2 id="wiki-items" className="mb-2 text-lg font-semibold">
                    {t('wiki.items')}
                </h2>
                {!links.work_items ? (
                    <p className="text-zinc-700 dark:text-zinc-300">{t('wiki.itemsOff')}</p>
                ) : links.items.length === 0 ? (
                    <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('wiki.noItems')}</p>
                ) : (
                    <ul aria-label={t('wiki.items')} className="flex flex-col gap-2 text-sm">
                        {links.items.map((item) => (
                            <li key={item.number}>
                                <ActionLink
                                    uiId={`wiki.item:${item.number}`}
                                    label={`${item.id} ${item.title}`}
                                    href={item.url}
                                    className="inline-flex py-1 underline"
                                />{' '}
                                {canEdit && (
                                    <ActionButton
                                        uiId={`wiki.unlink:${item.number}`}
                                        label={t('wiki.unlink', { item: item.id })}
                                        onPress={() => void run('DELETE', linksPath(spaceId, pageId, item.number))}
                                        disabledReason={busy ? t('ui.busy') : null}
                                        className="rounded-md border border-zinc-400 px-3 py-1"
                                    />
                                )}
                                {item.files.length > 0 && (
                                    <FileList
                                        files={item.files}
                                        label={t('wiki.itemFiles', { item: item.id })}
                                        uiIdOf={(file) => `wiki.item-file:${file.id}`}
                                    />
                                )}
                            </li>
                        ))}
                    </ul>
                )}
                {canEdit && links.work_items && candidates.length > 0 && (
                    <form onSubmit={link} className="mt-4 flex flex-wrap items-end gap-2">
                        <label className="block text-sm">
                            {t('wiki.linkItem')}
                            <Select
                                uiId="wiki.link-item"
                                label={t('wiki.linkItem')}
                                labelled
                                name="work_item"
                                options={candidates.map((item) => ({
                                    value: item.number.toString(),
                                    label: `WI-${item.number} ${item.title}`,
                                }))}
                                className={input}
                            />
                        </label>
                        <ActionButton
                            uiId="wiki.link"
                            label={t('wiki.linkSubmit')}
                            type="submit"
                            disabledReason={busy ? t('ui.busy') : null}
                            className={`${primaryAction} px-4 py-2`}
                        />
                    </form>
                )}
                {error !== null && <Alert className="mt-2">{error}</Alert>}
            </section>
            <section
                aria-labelledby="wiki-files"
                className="grow rounded-md border border-zinc-300 p-2 dark:border-zinc-700"
            >
                <h2 id="wiki-files" className="mb-2 text-lg font-semibold">
                    {t('wiki.files')}
                </h2>
                {links.files === null ? (
                    <p className="text-zinc-700 dark:text-zinc-300">{t('wiki.filesOff')}</p>
                ) : (
                    <>
                        <FileList
                            files={links.files}
                            label={t('wiki.files')}
                            uiIdOf={(file) => `wiki.file:${file.id}`}
                        />
                        <AttachForm
                            path={pageFilesPath(spaceId, pageId)}
                            uiIds={{ file: 'wiki.file', error: 'wiki.file-error', attach: 'wiki.attach' }}
                            mayAttach={mayAttach}
                            maxUpload={maxUpload}
                            reload={['links']}
                        />
                    </>
                )}
            </section>
        </div>
    );
}

// The wiki of a space (issue 35, CHT-08, GRD-04): the pages of the GitLab group wiki of the space's team,
// read and written here; GitLab keeps them and their history.
export default function Index({ space, wiki, current, limits, links, candidates, may_attach, max_upload }: Props) {
    const [editing, setEditing] = useState(false);
    const writable = wiki.can_edit && wiki.gitlab !== null;
    // A new page is changed once GitLab has it; the server refuses earlier (409).
    const waiting = current !== null && current.slug === null && current.sync_state === 'pending';

    return (
        <Page title={t('wiki.title', { space: space.name })}>
            {wiki.gitlab === null ? (
                <p className="mb-4 text-zinc-700 dark:text-zinc-300">{t('wiki.unlinked')}</p>
            ) : (
                <p className="mb-4 text-zinc-700 dark:text-zinc-300">
                    {t('wiki.storedIn', { group: wiki.gitlab.group_path })}{' '}
                    {wiki.gitlab.web_url !== null && (
                        <ActionAnchor
                            uiId="wiki.gitlab"
                            label={t('wiki.openGitLab')}
                            href={wiki.gitlab.web_url}
                            className="inline-block py-1 underline"
                        />
                    )}
                </p>
            )}

            {wiki.pages.length === 0 ? (
                wiki.gitlab !== null && <p className="mb-6 text-zinc-700 dark:text-zinc-300">{t('wiki.empty')}</p>
            ) : (
                <nav aria-label={t('wiki.pages')} className="mb-6">
                    <ul className="flex flex-wrap items-center gap-2 text-sm">
                        {wiki.pages.map((summary) => (
                            <li key={summary.id}>
                                <ActionLink
                                    uiId={`wiki.page:${summary.id}`}
                                    label={summary.title}
                                    href={wikiPath(space.id, summary.id)}
                                    aria-current={summary.id === current?.id ? 'page' : undefined}
                                    className={`inline-block rounded-md border px-2 py-1 ${summary.id === current?.id ? 'border-sky-700 font-semibold' : 'border-zinc-300 dark:border-zinc-600'}`}
                                />{' '}
                                <ClassBadge value={summary.class} />
                            </li>
                        ))}
                    </ul>
                </nav>
            )}

            {current !== null && (
                <article aria-labelledby="wiki-current" className="mb-6">
                    <h2 id="wiki-current" className="mb-2 text-lg font-semibold">
                        {current.title}
                    </h2>
                    <p className="mb-2 flex flex-wrap items-center gap-2 text-sm">
                        <ClassBadge value={current.class.class} />
                        <span
                            data-sync={current.sync_state}
                            className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700"
                        >
                            {t(stateLabel[current.sync_state])}
                        </span>
                        {current.web_url !== null && (
                            <ActionAnchor
                                uiId={`wiki.page-gitlab:${current.id}`}
                                label={t('wiki.openPageGitLab', { title: current.title })}
                                href={current.web_url}
                                className="inline-block py-1 underline"
                            >
                                {t('wiki.history')}
                            </ActionAnchor>
                        )}
                    </p>
                    <ClassProposal view={current.class} canDecide={wiki.can_edit} />
                    <AiHelp view={current.class} />
                    <div className="mb-2 rounded-md border border-zinc-300 p-3 whitespace-pre-wrap dark:border-zinc-700">
                        {current.content}
                    </div>
                    {writable && waiting && <p className="text-zinc-700 dark:text-zinc-300">{t('wiki.waiting')}</p>}
                    {writable && !waiting && (
                        <ActionButton
                            uiId={`wiki.edit:${current.id}`}
                            label={t('wiki.edit', { title: current.title })}
                            expanded={editing}
                            onPress={() => setEditing(!editing)}
                            className="rounded-md border border-zinc-400 px-3 py-1"
                        />
                    )}
                    {writable && !waiting && editing && (
                        <div className="mt-3">
                            <PageForm key={current.version} spaceId={space.id} page={current} limits={limits} />
                        </div>
                    )}
                </article>
            )}

            {current !== null && links !== null && (
                <Beside
                    key={current.id}
                    spaceId={space.id}
                    pageId={current.id}
                    links={links}
                    candidates={candidates}
                    canEdit={wiki.can_edit}
                    mayAttach={may_attach}
                    maxUpload={max_upload}
                />
            )}

            {writable && (
                <section aria-labelledby="wiki-new">
                    <h2 id="wiki-new" className="mb-2 text-lg font-semibold">
                        {t('wiki.newPage')}
                    </h2>
                    <PageForm spaceId={space.id} page={null} limits={limits} />
                </section>
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
