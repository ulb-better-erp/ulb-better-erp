import { type FormEvent, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, TextArea } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { ANSWER_PATH, type Asked, formText, germanDate } from './feedback';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

// Questions about service drafts on the portal (SLC-09.10, SLC-09.11): each with the draft's name and deadline;
// the person answers until the deadline, a later answer replaces the earlier one. Who asked stays out.
export default function FeedbackQuestions({ questions: initial }: { questions: Asked[] }) {
    const [questions, setQuestions] = useState(initial);
    // The message stands beside the question it belongs to.
    const [error, setError] = useState<{ at: number; text: string } | null>(null);
    const [sent, setSent] = useState<number | null>(null);
    const [busy, setBusy] = useState(false);

    const send = (event: FormEvent<HTMLFormElement>, feedbackId: number) => {
        event.preventDefault();
        const answer = formText(new FormData(event.currentTarget), 'answer');
        setBusy(true);
        setError(null);
        setSent(null);
        void command('PUT', ANSWER_PATH, { feedback_id: feedbackId, answer })
            .then((result) => {
                setQuestions((result as { questions: Asked[] }).questions);
                setSent(feedbackId);
            })
            .catch((failure: unknown) => {
                setError({
                    at: feedbackId,
                    text: failure instanceof CommandError ? failure.message : String(failure),
                });
            })
            .finally(() => setBusy(false));
    };

    return (
        <section aria-labelledby="service-feedback-portal-title" className={`${sheet} mt-6`}>
            <h2 id="service-feedback-portal-title" className="mb-2 text-lg font-semibold">
                {t('services.feedback.portal')}
            </h2>
            <ul aria-label={t('services.feedback.portal')} className="flex flex-col gap-4">
                {questions.map((question) => (
                    <li key={question.feedback_id} data-question={question.feedback_id} className="flex flex-col gap-1">
                        <span className={muted}>
                            {t('services.feedback.about', {
                                code: question.service_id,
                                name: question.name,
                                due: germanDate(question.due_on),
                            })}
                        </span>
                        <span className="font-medium whitespace-pre-line">{question.question}</span>
                        {question.answer !== null && (
                            <span className="whitespace-pre-line">
                                {t('services.feedback.answered_with', { answer: question.answer })}
                            </span>
                        )}
                        {question.open ? (
                            <form
                                onSubmit={(event) => send(event, question.feedback_id)}
                                className="flex max-w-2xl flex-col gap-2"
                            >
                                <label className="block">
                                    {t('services.feedback.your_answer')}
                                    <TextArea
                                        uiId={`services.feedback-answer:${uiKey(String(question.feedback_id))}`}
                                        label={t('services.feedback.your_answer')}
                                        labelled
                                        name="answer"
                                        required
                                        maxLength={2000}
                                        rows={3}
                                        defaultValue={question.answer ?? ''}
                                        className={field}
                                    />
                                </label>
                                {error?.at === question.feedback_id && <Alert>{error.text}</Alert>}
                                {sent === question.feedback_id && (
                                    <p role="status" className="font-medium">
                                        {t('services.feedback.sent')}
                                    </p>
                                )}
                                <ActionButton
                                    uiId={`services.feedback-send:${uiKey(String(question.feedback_id))}`}
                                    label={t('services.feedback.send')}
                                    type="submit"
                                    disabledReason={busy ? t('ui.busy') : null}
                                    className={`${primaryAction} self-start px-4 py-2`}
                                />
                            </form>
                        ) : (
                            <span className={muted}>{t('services.feedback.closed')}</span>
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
}
