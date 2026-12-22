import { t } from '../i18n';
import { ActionLink } from '../ui/controls';
import Badge from './Badge';
import ClassBadge from './ClassBadge';
import { type BadgeInfo, badgeStore } from './badges';

/** Other entries linked to `artifact`, such as a ticket and the work items made from it (WI-06). */
export default function Linked({ artifact, linked }: { artifact: string; linked: { other: BadgeInfo }[] }) {
    badgeStore.seed(linked.map((link) => link.other));
    return (
        <>
            {linked.length > 0 && (
                <ul aria-label={t('workItems.linkedArtifacts')} className="flex flex-col gap-2 text-sm">
                    {linked.map(({ other }) => (
                        <li key={other.id} className="flex flex-wrap items-center gap-2">
                            <Badge badge={other} />
                            <ClassBadge value={other.class} />
                            <span>{other.title}</span>
                        </li>
                    ))}
                </ul>
            )}
            <ActionLink
                uiId={`references.edit-links:${artifact}`}
                label={t('workItems.editLinks')}
                href={`/references/${artifact}`}
                className="inline-flex py-1 text-sm underline"
            />
        </>
    );
}
