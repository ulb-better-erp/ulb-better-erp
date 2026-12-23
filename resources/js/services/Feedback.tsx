import { type FormEvent, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, Field, TextArea } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { answered, dayAfter, type Feedback as Loaded, feedbackPath, formText, germanDate } from './feedback';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

// Feedback on a service draft (SLC-09.10, SLC-09.11): its product owner asks persons a question with a deadline;
// the answers show here for the draft's editors. Anyone else gets nothing, so the panel stays away.
export default function Feedback({ serviceId }: { serviceId: number }) {
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const path = feedbackPath(serviceId);

    useEffect(() => {
        let current = true;
        void command('GET', path)
            .then((answer) => {
                if (current) setLoaded(answer as Loaded);
            })
            .catch((failure: unknown) => {
                if (!current || (failure instanceof CommandError && failure.status === 404)) return;
                setError(failure instanceof CommandError ? failure.message : String(failure));
            });
        return () => {
            current = false;
        };
    }, [path]);

    if (loaded === null) return error === null ? null : <Alert>{error}</Alert>;

    const ask = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const form = event.currentTarget;
        const data = new FormData(form);
        setBusy(true);
        setError(null);
        void command('POST', path, {
            question: formText(data, 'question'),
            due_on: formText(data, 'due'),
            asked: data.getAll('asked').map(Number),
        })
            .then((answer) => {
                setLoaded(answer as Loaded);
                form.reset();
            })
            .catch((failure: unknown) => {
                setError(failure instanceof CommandError ? failure.message : String(failure));
            })
            .finally(() => setBusy(false));
    };

    return (
        <section aria-labelledby="service-feedback-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="service-feedback-title" className="mb-2 text-lg font-semibold">
                {t('services.feedback.title')}
            </h2>
            {loaded.requests.length === 0 ? (
                <p className={muted}>{t('services.feedback.none')}</p>
            ) : (
                <ul aria-label={t('services.feedback.title')} className="flex flex-col gap-3">
                    {loaded.requests.map((request) => (
                        <li key={request.id} data-request={request.id} className="flex flex-col gap-1">
                            <span className="font-medium">
                                {t('services.feedback.asked', {
                                    question: request.question,
                                    due: germanDate(request.due_on),
                                })}
                                {!request.open && ` · ${t('services.feedback.closed')}`}
                            </span>
                            <span className={muted}>
                                {t('services.feedback.count', {
                                    answered: String(answered(request)),
                                    total: String(request.answers.length),
                                })}
                            </span>
                            <ul className="list-disc pl-6">
                                {request.answers.map((answer, index) => {
                                    const name = answer.name ?? t('services.feedback.someone');
                                    return (
                                        <li key={answer.user_id ?? `hidden-${index}`} className="whitespace-pre-line">
                                            {answer.answer === null
                                                ? t('services.feedback.waiting', { name })
                                                : t('services.feedback.answer_of', { name, answer: answer.answer })}
                                        </li>
                                    );
                                })}
                            </ul>
                        </li>
                    ))}
                </ul>
            )}
            {loaded.may_ask && loaded.choices.length === 0 && (
                <p className={muted}>{t('services.feedback.no_persons')}</p>
            )}
            {loaded.may_ask && loaded.choices.length > 0 && (
                <form onSubmit={ask} className="mt-3 flex max-w-2xl flex-col gap-3">
                    <label className="block">
                        {t('services.feedback.question')}
                        <TextArea
                            uiId="services.feedback-question"
                            label={t('services.feedback.question')}
                            labelled
                            name="question"
                            required
                            maxLength={500}
                            rows={2}
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('services.feedback.due')}
                        <Field
                            uiId="services.feedback-due"
                            label={t('services.feedback.due')}
                            labelled
                            name="due"
                            required
                            inputMode="numeric"
                            pattern="[0-9]{4}-[0-9]{2}-[0-9]{2}"
                            defaultValue={dayAfter(new Date(), 14)}
                            className={field}
                        />
                    </label>
                    <fieldset>
                        <legend>{t('services.feedback.persons')}</legend>
                        <ul className="mt-1 flex flex-col gap-1">
                            {loaded.choices.map((choice) => (
                                <li key={choice.id}>
                                    <label className="flex items-center gap-2">
                                        <Field
                                            uiId={`services.feedback-person:${uiKey(String(choice.id))}`}
                                            label={choice.name}
                                            labelled
                                            type="checkbox"
                                            name="asked"
                                            value={String(choice.id)}
                                        />
                                        <span>{choice.name}</span>
                                    </label>
                                </li>
                            ))}
                        </ul>
                    </fieldset>
                    {error !== null && <Alert>{error}</Alert>}
                    <ActionButton
                        uiId="services.feedback-ask"
                        label={t('services.feedback.ask')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
        </section>
    );
}
