import type { ReactNode } from 'react';

import { t, type TextKey } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { draftNote } from '../../services/project';
import { ActionLink } from '../../ui/controls';
import { uiKey } from '../../ui/registry';

type SlotKey = 'board' | 'items' | 'desk' | 'wiki' | 'files' | 'chat';

interface Space {
    id: number;
    name: string;
    class: string;
    team: { id: number; name: string | null };
    sections: { id: number; name: string }[];
    slots: { slot: SlotKey; href: string }[];
}

const slotLabel: Record<SlotKey, TextKey> = {
    board: 'spaces.board',
    items: 'spaces.items',
    desk: 'spaces.desk',
    wiki: 'spaces.wiki',
    files: 'spaces.files',
    chat: 'spaces.chat',
};

// A team's space (issue 10): its services as sections and the slots that switched-on bundles fill.
// Other bundles add notes (SLC-09.6: the service draft whose project the space is), for whoever may read them.
export default function Show({ space, notes }: { space: Space; notes?: Record<string, unknown> }) {
    const draft = draftNote(notes);
    return (
        <Page title={space.name}>
            <p className="text-zinc-700 dark:text-zinc-300">
                {space.team.name && <span>{t('spaces.team', { team: space.team.name })} · </span>}
                <span data-class={space.class}>{t('spaces.class', { class: space.class })}</span>
            </p>
            {draft !== null && (
                <p className="mt-2">
                    {t('spaces.draft')}{' '}
                    <ActionLink
                        uiId={`spaces.draft:${uiKey(draft.service_id)}`}
                        label={t('spaces.draftLink', {
                            code: draft.service_id,
                            name: draft.name,
                            segment: draft.segment_label,
                            phase: draft.phase_label,
                        })}
                        href={`/services/${draft.id}`}
                        className="inline-block py-1 underline"
                    />
                </p>
            )}

            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('spaces.slots')}</h2>
            {space.slots.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('spaces.noSlots')}</p>
            ) : (
                <ul aria-label={t('spaces.slots')} className="flex flex-wrap gap-2">
                    {space.slots.map((slot) => (
                        <li key={slot.slot}>
                            <ActionLink
                                uiId={`spaces.slot:${slot.slot}`}
                                label={t(slotLabel[slot.slot])}
                                href={slot.href}
                                className="block rounded-md border border-zinc-300 px-4 py-2 hover:bg-zinc-100 dark:border-zinc-600 dark:hover:bg-zinc-800"
                            >
                                {t(slotLabel[slot.slot])}
                            </ActionLink>
                        </li>
                    ))}
                </ul>
            )}

            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('spaces.sections')}</h2>
            {space.sections.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('spaces.noSections')}</p>
            ) : (
                <ul aria-label={t('spaces.sections')} className="list-disc pl-6">
                    {space.sections.map((section) => (
                        <li key={section.id}>{section.name}</li>
                    ))}
                </ul>
            )}
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
