import { type FormEvent, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, ActionLink, Alert, Field, Select, TextArea } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { type IdeaSection, IDEAS_PATH, type Similar, type Submitted, withIdea } from './ideas';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

/** A text field of a submitted form; `''` for a missing one. */
function text(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
}

// Service ideas on the portal (SLC-09.3, SLC-09.4): anyone in the library hands an idea to a unit whose intake is
// open; it becomes a draft there. After submitting, the services with a similar name the person may read are
// listed, so they can see whether the idea already exists. Their own ideas show name, text and phase only.
export default function ServiceIdeas({ section }: { section: IdeaSection }) {
    const [ideas, setIdeas] = useState(section.ideas);
    const [similar, setSimilar] = useState<Similar[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const form = event.currentTarget;
        const data = new FormData(form);
        setBusy(true);
        setError(null);
        void command('POST', IDEAS_PATH, {
            owner_unit_id: Number(text(data, 'unit')),
            name: text(data, 'name').trim(),
            short_description: text(data, 'short').trim(),
        })
            .then((answer) => {
                const submitted = answer as Submitted;
                setIdeas((current) => withIdea(current, submitted.idea));
                setSimilar(submitted.similar);
                form.reset();
            })
            .catch((failure: unknown) => {
                setError(failure instanceof CommandError ? failure.message : String(failure));
            })
            .finally(() => setBusy(false));
    };

    return (
        <section aria-labelledby="service-ideas-title" className={`${sheet} mt-6`}>
            <h2 id="service-ideas-title" className="mb-2 text-lg font-semibold">
                {t('services.ideas.title')}
            </h2>
            {section.intakes.length === 0 ? (
                <p className={muted}>{t('services.ideas.closed')}</p>
            ) : (
                <form onSubmit={submit} className="flex max-w-2xl flex-col gap-3">
                    <p className={muted}>{t('services.ideas.intro')}</p>
                    <label className="block">
                        {t('services.ideas.unit')}
                        <Select
                            uiId="services.idea-unit"
                            label={t('services.ideas.unit')}
                            labelled
                            name="unit"
                            required
                            options={section.intakes.map((intake) => ({
                                value: String(intake.owner_unit_id),
                                label: intake.name,
                            }))}
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('services.ideas.name')}
                        <Field
                            uiId="services.idea-name"
                            label={t('services.ideas.name')}
                            labelled
                            name="name"
                            required
                            maxLength={120}
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('services.ideas.short')}
                        <TextArea
                            uiId="services.idea-short"
                            label={t('services.ideas.short')}
                            labelled
                            name="short"
                            required
                            maxLength={300}
                            rows={3}
                            className={field}
                        />
                    </label>
                    {error !== null && <Alert>{error}</Alert>}
                    <ActionButton
                        uiId="services.idea-submit"
                        label={t('services.ideas.submit')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
            {similar !== null && (
                <div role="status" className="mt-3">
                    <p className="font-medium">{t('services.ideas.sent')}</p>
                    {similar.length === 0 ? (
                        <p className={muted}>{t('services.ideas.no_similar')}</p>
                    ) : (
                        <>
                            <p>{t('services.ideas.similar')}</p>
                            <ul aria-label={t('services.ideas.similar')} className="list-disc pl-6">
                                {similar.map((service) => (
                                    <li key={service.id}>
                                        <ActionLink
                                            uiId={`services.idea-similar:${uiKey(service.service_id)}`}
                                            label={t('services.ideas.similar_one', {
                                                code: service.service_id,
                                                name: service.name,
                                            })}
                                            href={`/services/${service.id}`}
                                            className="inline-block py-1 underline"
                                        />
                                    </li>
                                ))}
                            </ul>
                        </>
                    )}
                </div>
            )}
            <h3 className="mt-4 font-semibold">{t('services.ideas.mine')}</h3>
            {ideas.length === 0 ? (
                <p className={muted}>{t('services.ideas.none')}</p>
            ) : (
                <ul aria-label={t('services.ideas.mine')} className="flex flex-col gap-2">
                    {ideas.map((idea) => (
                        <li key={idea.id} data-idea={uiKey(idea.service_id)} className="flex flex-col">
                            <span className="font-medium">
                                {t('services.ideas.idea', { code: idea.service_id, name: idea.name })}
                            </span>
                            <span className={muted}>{idea.short_description}</span>
                            <span className={muted}>
                                {t('services.ideas.stage', { segment: idea.segment_label, phase: idea.phase_label })}
                            </span>
                        </li>
                    ))}
                </ul>
            )}
        </section>
    );
}
