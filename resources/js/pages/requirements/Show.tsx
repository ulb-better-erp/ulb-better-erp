import { type ReactNode, useState } from 'react';

import Panel from '../../approvals/Panel';
import Chain from '../../requirements/Chain';
import Parties from '../../requirements/Parties';
import PenpotLinks from '../../requirements/PenpotLinks';
import { t } from '../../i18n';
import Editor from '../../requirements/Editor';
import Marked from '../../requirements/Marked';
import { changedKeys, type Detail, type Limits, type VersionEntry } from '../../requirements/types';
import ClassBadge from '../../references/ClassBadge';
import AiHelp from '../../references/AiHelp';
import ClassProposal from '../../references/ClassProposal';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    requirement: Detail;
    limits: Limits;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

function Changes({ entry }: { entry: VersionEntry }) {
    const keys = changedKeys(entry.changes);
    const parts = [
        keys.added === '' ? null : t('requirements.added', { keys: keys.added }),
        keys.changed === '' ? null : t('requirements.changed', { keys: keys.changed }),
        keys.removed === '' ? null : t('requirements.removed', { keys: keys.removed }),
    ].filter((part): part is string => part !== null);
    return parts.length === 0 ? null : <span className={muted}>{parts.join(' · ')}</span>;
}

// One requirement (issue 72, ANF-01, ANF-07, ANF-08): its numbered sections with images and markers, its
// versions with what each changed, the released version, and the approvals right of the document.
export default function Show({ requirement, limits }: Props) {
    const [editing, setEditing] = useState(false);
    const shown = requirement.version;
    const newest = shown.number === requirement.current_version;
    return (
        <Page title={`${requirement.ref} ${shown.title}`}>
            <div className="grid gap-4 lg:grid-cols-[1fr_20rem]">
                <div className="min-w-0">
                    <p className={`mb-2 ${muted}`}>
                        <ClassBadge value={requirement.class.class} /> {requirement.ref} ·{' '}
                        {t('requirements.inSpace', { space: requirement.space.name })} ·{' '}
                        {t('requirements.version', { version: String(shown.number) })}
                    </p>
                    <ClassProposal view={requirement.class} canDecide={requirement.may_write} />
                    <AiHelp view={requirement.class} />
                    {requirement.submitted !== null && (
                        <p className={`mb-2 ${muted}`}>
                            {requirement.submitted.mine
                                ? t('requirements.submittedMine', { intake: requirement.submitted.intake })
                                : t('requirements.submittedVia', { intake: requirement.submitted.intake })}
                        </p>
                    )}
                    {requirement.sees_space && (
                        <p className="mb-2">
                            {requirement.state === null
                                ? t('requirements.noState')
                                : t('requirements.state', { state: requirement.state })}{' '}
                            <ActionLink
                                uiId="requirements.workflow"
                                label={t('requirements.workflow', { ref: requirement.ref })}
                                href={`/workflows/documents/${requirement.ref}`}
                                className="inline-block py-1 underline"
                            >
                                {t('requirements.workflowShort')}
                            </ActionLink>
                        </p>
                    )}
                    {requirement.release_note !== null && (
                        <p className="mb-4 rounded-md border border-zinc-300 p-2 text-sm dark:border-zinc-700">
                            {requirement.release_note}
                        </p>
                    )}
                    {!newest && (
                        <p className="mb-4 text-sm">
                            {t('requirements.oldVersion', {
                                version: String(shown.number),
                                latest: String(requirement.current_version),
                            })}
                        </p>
                    )}

                    {editing ? (
                        <Editor requirement={requirement} limits={limits} onClose={() => setEditing(false)} />
                    ) : (
                        <>
                            {requirement.may_write && newest && (
                                <div className="mb-4">
                                    <ActionButton
                                        uiId="requirements.edit"
                                        label={t('requirements.edit')}
                                        onPress={() => setEditing(true)}
                                        className={`${primaryAction} px-4 py-2`}
                                    />
                                </div>
                            )}
                            <h2 className="mb-2 text-lg font-semibold">{t('requirements.sections')}</h2>
                            <ol aria-label={t('requirements.sections')} className="mb-6 flex flex-col gap-3">
                                {shown.sections.map((section) => (
                                    <li key={section.key}>
                                        <p className="font-semibold">
                                            {section.key} {section.heading}
                                        </p>
                                        {section.text !== '' && <p className="whitespace-pre-wrap">{section.text}</p>}
                                        {section.images.map((image, index) => (
                                            <Marked
                                                key={index}
                                                image={image}
                                                spaceId={requirement.space.id}
                                                scale={limits.scale}
                                            />
                                        ))}
                                    </li>
                                ))}
                            </ol>
                        </>
                    )}

                    <h2 className="mb-2 text-lg font-semibold">{t('requirements.versions')}</h2>
                    <ol aria-label={t('requirements.versions')} className="flex flex-col gap-2">
                        {requirement.versions.map((entry) => (
                            <li key={entry.number} className="flex flex-wrap items-center gap-3 text-sm">
                                <ActionLink
                                    uiId={`requirements.version:${entry.number}`}
                                    label={t('requirements.showVersion', { version: String(entry.number) })}
                                    href={`/requirements/${requirement.id}?version=${entry.number}`}
                                    aria-current={entry.number === shown.number ? 'true' : undefined}
                                    className="inline-block py-1 underline"
                                >
                                    {t('requirements.version', { version: String(entry.number) })}
                                </ActionLink>
                                <span className={muted}>{new Date(entry.created_at).toLocaleString('de-DE')}</span>
                                {entry.number === requirement.current_version && (
                                    <span className={muted}>{t('requirements.newest')}</span>
                                )}
                                {entry.released && (
                                    <span className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700">
                                        {t('requirements.releasedMark')}
                                    </span>
                                )}
                                <Changes entry={entry} />
                            </li>
                        ))}
                    </ol>
                </div>
                <div className="self-start">
                    {requirement.sees_space && <Panel artifact={requirement.ref} />}
                    <Chain requirementId={requirement.id} />
                    {requirement.sees_space && <Parties requirementId={requirement.id} />}
                    <PenpotLinks requirementId={requirement.id} sections={shown.sections} />
                </div>
            </div>
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
