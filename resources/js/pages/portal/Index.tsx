import type { ReactNode } from 'react';

import { t } from '../../i18n';
import type { PortalEntry } from '../../portal/types';
import { askedSection } from '../../services/feedback';
import FeedbackQuestions from '../../services/FeedbackQuestions';
import { ideaSection } from '../../services/ideas';
import ServiceIdeas from '../../services/ServiceIdeas';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionAnchor, ActionLink } from '../../ui/controls';
import { uiKey } from '../../ui/registry';

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const mark = 'rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700';

// The slim page of stakeholders and product owners (issue 76, STK-02, STK-05): their own requirements with the
// stage of each section in plain words and where to see it; no tickets, boards or work items, not even counts.
// Other bundles add sections by key (SLC-09.3: service ideas; SLC-09.10: questions about service drafts); a section
// is missing while its bundle is off.
export default function Index({
    requirements,
    sections,
}: {
    requirements: PortalEntry[];
    sections?: Record<string, unknown>;
}) {
    const ideas = ideaSection(sections);
    const asked = askedSection(sections);
    return (
        <Page title={t('portal.title')}>
            <p className="mb-4 max-w-2xl">{t('portal.intro')}</p>
            {requirements.length === 0 ? (
                <p>{t('portal.empty')}</p>
            ) : (
                <ul aria-label={t('portal.list')} className="flex flex-col gap-2">
                    {requirements.map((requirement) => (
                        <li
                            key={requirement.id}
                            className="flex flex-col gap-1 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
                        >
                            <ActionLink
                                uiId={`portal.open:${uiKey(requirement.ref)}`}
                                label={t('portal.open', { ref: requirement.ref, title: requirement.title })}
                                href={requirement.url}
                                className="inline-block py-1 font-semibold underline"
                            >
                                {requirement.title}
                            </ActionLink>
                            <span className={muted}>{requirement.why.join(' · ')}</span>
                            <ol
                                aria-label={t('portal.sections', { ref: requirement.ref })}
                                className="flex flex-col gap-1"
                            >
                                {requirement.sections.map((section) => (
                                    <li key={section.key} className="flex flex-wrap items-center gap-3">
                                        <span>
                                            {t('portal.section', { key: section.key, heading: section.heading })}
                                        </span>
                                        <span className={mark}>{t('portal.stage', { stage: section.stage })}</span>
                                        {section.environment !== null && (
                                            <ActionAnchor
                                                uiId={`portal.place:${uiKey(requirement.ref)}-${uiKey(section.key)}`}
                                                label={t('portal.place', { name: section.environment.name })}
                                                href={section.environment.url}
                                                rel="noopener noreferrer"
                                                target="_blank"
                                                className="inline-block py-1 underline"
                                            >
                                                {t('portal.place', { name: section.environment.name })}
                                            </ActionAnchor>
                                        )}
                                    </li>
                                ))}
                            </ol>
                        </li>
                    ))}
                </ul>
            )}
            {asked !== null && asked.length > 0 && <FeedbackQuestions questions={asked} />}
            {ideas !== null && <ServiceIdeas section={ideas} />}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
