import { t } from '../i18n';
import RefText from '../references/RefText';
import { ActionAnchor, ActionButton, ActionLink } from '../ui/controls';
import { primaryAction } from '../ui/surfaces';
import { fullPagePath } from './detailMode';
import type { WorkItemCard } from './types';

/**
 * The short info of a work item (WI-01): kind, title, state, team and the GitLab issue, with "Schließen"
 * and "Groß öffnen". The same in the dialog and docked at the bottom of the page.
 */
export default function ShortInfo({
    item,
    headingId,
    onClose,
}: {
    item: WorkItemCard;
    headingId: string;
    onClose: () => void;
}) {
    return (
        <>
            <p className="text-sm text-zinc-600 dark:text-zinc-400">{t('workItems.kind')}</p>
            <h2 id={headingId} className="mt-1 text-lg font-semibold">
                <span className="font-mono">{item.id}</span> {item.title}
            </h2>
            <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-3 text-sm">
                <dt>{t('workItems.state')}</dt>
                <dd>{item.state_label}</dd>
                <dt>{t('workItems.sync')}</dt>
                <dd>{t(`workItems.syncStates.${item.sync_state}`)}</dd>
                <dt>{t('workItems.team')}</dt>
                <dd>
                    <RefText text={`ORG-${item.org_unit_id}`} />
                </dd>
            </dl>
            <p className="mt-2">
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
            <div className="mt-4 flex justify-end gap-2">
                <ActionButton
                    uiId={`work-items.close:${item.id}`}
                    label={t('references.close')}
                    onPress={onClose}
                    className="rounded-md px-3 py-1.5 hover:bg-zinc-200 dark:hover:bg-zinc-800"
                />
                <ActionLink
                    uiId={`work-items.open-full:${item.id}`}
                    label={t('references.openFull')}
                    href={fullPagePath(item.number)}
                    className={`${primaryAction} px-3 py-1.5`}
                />
            </div>
        </>
    );
}
