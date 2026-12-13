import { router } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useState } from 'react';

import { size } from '../../files/size';
import { command, CommandError } from '../../http/command';
import { t, type TextKey } from '../../i18n';
import type { BadgeInfo } from '../../references/badges';
import Linked from '../../references/Linked';
import RefText from '../../references/RefText';
import ChatPanel from '../../shell/ChatPanel';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionAnchor, ActionButton, Field, FieldError } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';
import { base64OfDataUrl } from '../../work-items/detailMode';
import type { Measure } from '../../work-items/measure';
import { MeasurePanel } from '../../work-items/MeasurePanel';
import {
    type Checklist,
    ChecklistPanel,
    type Flow,
    HistoryPanel,
    type LinkKind,
    type LinkRow,
    LinksPanel,
} from '../../work-items/Panels';
import type { WorkItemCard } from '../../work-items/types';

type Panel = 'thread' | 'details' | 'gitlab' | 'files' | 'links' | 'measure' | 'checklist' | 'history';

interface FileRow {
    id: number;
    name: string;
    size: number;
    content_type: string;
    uploaded_at: string;
    url: string;
}

interface MergeRequest {
    project_id: number;
    iid: number;
    title: string;
    state: string;
    web_url: string;
    pipeline: { status: string; web_url: string | null } | null;
}

interface Props {
    item: WorkItemCard;
    org_unit: string;
    space: { id: number; name: string } | null;
    thread: boolean;
    delivery: { merge_requests: MergeRequest[] };
    files: FileRow[] | null;
    files_refused: string | null;
    may_attach: boolean;
    max_upload: number;
    panels: Panel[];
    links: { links: LinkRow[]; blocked: boolean };
    measure: Measure | null;
    linked: { other: BadgeInfo }[];
    checklist: Checklist;
    flow: Flow;
    link_kinds: LinkKind[];
}

const panelTitle: Record<Panel, TextKey> = {
    thread: 'workItems.panels.thread',
    details: 'workItems.panels.details',
    gitlab: 'workItems.panels.gitlab',
    files: 'workItems.panels.files',
    links: 'workItems.panels.links',
    measure: 'workItems.panels.measure',
    checklist: 'workItems.panels.checklist',
    history: 'workItems.panels.history',
};

function readAsBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(base64OfDataUrl(typeof reader.result === 'string' ? reader.result : ''));
        reader.onerror = () => reject(reader.error ?? new Error('read'));
        reader.readAsDataURL(file);
    });
}

// The full page of a work item (issue 22, WI-08): thread, details, GitLab and files side by side; on a
// narrow screen one below the other.
export default function Show(props: Props) {
    const { item, panels } = props;
    return (
        <Page title={`${item.id} ${item.title}`} v4Reference={item.id}>
            <div className="flex flex-wrap gap-3">
                {panels.map((panel) => (
                    <section
                        key={panel}
                        aria-labelledby={`panel-${panel}`}
                        className="grow rounded-md border border-zinc-300 p-2 dark:border-zinc-700"
                    >
                        <h2 id={`panel-${panel}`} className="mb-2 text-lg font-semibold">
                            {t(panelTitle[panel])}
                        </h2>
                        <PanelBody panel={panel} {...props} />
                    </section>
                ))}
            </div>
        </Page>
    );
}

function PanelBody({ panel, ...props }: Props & { panel: Panel }) {
    switch (panel) {
        case 'thread':
            return props.thread && props.space !== null ? (
                <ChatPanel target={{ spaceId: props.space.id, thread: props.item.id, artifact: props.item.id }} />
            ) : (
                <p className="text-zinc-700 dark:text-zinc-300">{t('workItems.noThread')}</p>
            );
        case 'details':
            return <Details {...props} />;
        case 'gitlab':
            return <GitLab {...props} />;
        case 'files':
            return <Files {...props} />;
        case 'links':
            return (
                <>
                    <LinksPanel
                        number={props.item.number}
                        links={props.links.links}
                        blocked={props.links.blocked}
                        kinds={props.link_kinds}
                        mayWrite={props.checklist.may_write}
                    />
                    <Linked artifact={props.item.id} linked={props.linked} />
                </>
            );
        case 'measure':
            return (
                <MeasurePanel
                    key={props.measure?.parts.find((part) => part.number === props.item.number)?.forecast_on ?? ''}
                    number={props.item.number}
                    measure={props.measure}
                    mayWrite={props.checklist.may_write}
                />
            );
        case 'checklist':
            return <ChecklistPanel checklist={props.checklist} />;
        case 'history':
            return <HistoryPanel artifact={props.item.id} flow={props.flow} />;
    }
}

function Details({ item, org_unit, space }: Props) {
    return (
        <dl className="grid grid-cols-[auto_1fr] gap-x-3 text-sm">
            <dt>{t('workItems.state')}</dt>
            <dd>{item.state_label}</dd>
            <dt>{t('workItems.sync')}</dt>
            <dd>{t(`workItems.syncStates.${item.sync_state}`)}</dd>
            <dt>{t('workItems.team')}</dt>
            <dd>
                <RefText text={org_unit} />
            </dd>
            <dt>{t('workItems.space')}</dt>
            <dd>{space === null ? t('workItems.noSpace') : space.name}</dd>
        </dl>
    );
}

function GitLab({ item, delivery }: Props) {
    return (
        <>
            <p>
                {item.web_url === null ? (
                    t('workItems.notInGitlab')
                ) : (
                    <ActionAnchor
                        uiId={`work-items.gitlab:${item.id}`}
                        label={t('workItems.gitlabIssue')}
                        href={item.web_url}
                        className="inline-flex py-1 underline"
                    />
                )}
            </p>
            <h3 className="mt-2 font-semibold">{t('workItems.mergeRequests')}</h3>
            {delivery.merge_requests.length === 0 ? (
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noMergeRequests')}</p>
            ) : (
                <ul aria-label={t('workItems.mergeRequests')} className="flex flex-col gap-2 text-sm">
                    {delivery.merge_requests.map((request) => (
                        <li key={`${request.project_id}-${request.iid}`}>
                            <ActionAnchor
                                uiId={`work-items.merge-request:${request.project_id}-${request.iid}`}
                                label={`!${request.iid} ${request.title}`}
                                href={request.web_url}
                                className="inline-flex py-1 underline"
                            />{' '}
                            ({request.state})
                            {request.pipeline !== null && (
                                <span> · {t('workItems.pipeline', { status: request.pipeline.status })}</span>
                            )}
                        </li>
                    ))}
                </ul>
            )}
        </>
    );
}

function Files({ item, files, files_refused, may_attach, max_upload }: Props) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    if (files === null) return <p className="text-zinc-700 dark:text-zinc-300">{files_refused}</p>;
    const submit = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const form = event.currentTarget;
        const chosen = new FormData(form).get('file');
        if (!(chosen instanceof File) || chosen.name === '') {
            setError(t('workItems.attachChoose'));
            return;
        }
        setBusy(true);
        setError(null);
        try {
            await command('POST', `/api/work-items/${item.number}/files`, {
                name: chosen.name,
                content: await readAsBase64(chosen),
            });
            form.reset();
            router.reload({ only: ['files'] });
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        } finally {
            setBusy(false);
        }
    };
    const label = t('workItems.attach', { max: size(max_upload) });
    return (
        <>
            {files.length === 0 ? (
                <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noFiles')}</p>
            ) : (
                <ul aria-label={t('workItems.panels.files')} className="flex flex-col gap-2 text-sm">
                    {files.map((file) => (
                        <li key={file.id}>
                            {/* A full page load: the download is a file, not a page. */}
                            <ActionAnchor
                                uiId={`work-items.file:${file.id}`}
                                label={t('files.download', { name: file.name })}
                                href={file.url}
                                className="inline-flex py-1 underline"
                            >
                                {file.name}
                            </ActionAnchor>{' '}
                            ({size(file.size)})
                        </li>
                    ))}
                </ul>
            )}
            <form onSubmit={(event) => void submit(event)} className="mt-4 flex flex-wrap items-end gap-2">
                <label className="block text-sm">
                    {label}
                    <Field
                        uiId="work-items.file"
                        label={label}
                        labelled
                        error={error}
                        errorId="work-items.file-error"
                        name="file"
                        type="file"
                        disabled={!may_attach}
                        className="mt-1 block"
                    />
                </label>
                <ActionButton
                    uiId="work-items.attach"
                    label={busy ? t('ui.busy') : t('workItems.attachSubmit')}
                    type="submit"
                    disabledReason={may_attach ? (busy ? t('ui.busy') : null) : t('workItems.noAttachRight')}
                    className={`${primaryAction} px-4 py-2`}
                />
                <FieldError id="work-items.file-error" error={error} className="w-full" />
            </form>
        </>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
