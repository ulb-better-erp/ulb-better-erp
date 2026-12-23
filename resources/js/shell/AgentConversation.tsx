import { usePage } from '@inertiajs/react';
import { useCallback, useEffect, useState, type FormEvent } from 'react';

import { CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Alert, Field, FieldError } from '../ui/controls';
import { clearSent } from '../ui/fields';
import { primaryAction } from '../ui/surfaces';
import {
    AGENT_EVENT,
    addAgentMessage,
    addOlderAgentMessages,
    awaitsAnswer,
    channelOf,
    clearConversation,
    loadConversation,
    parseAgentMessage,
    refreshConversation,
    sendToAgent,
    type AgentMessage,
    type Conversation,
} from './agentApi';
import { LiveChannel, useLiveEnabled } from './live';
import ProposalCards from './ProposalCards';
import { userId } from './props';

/** Without live delivery the conversation reloads on this timer; while an answer is awaited, faster. */
const RELOAD_MS = 15_000;
const WAITING_RELOAD_MS = 4_000;
/** With live delivery it still reloads, slowly, in case a message was missed. */
const LIVE_RELOAD_MS = 60_000;

type Failure = 'off' | 'failed' | null;

function failureOf(error: unknown): Failure {
    return error instanceof CommandError && error.status === 404 ? 'off' : 'failed';
}

/**
 * The private conversation with the agent (CHT-09.2): only the signed-in person reads it. New messages
 * (the agent's answer) arrive over `users.{id}.agent`; without live delivery the view reloads on a timer.
 */
export default function AgentConversation() {
    const liveEnabled = useLiveEnabled();
    const me = userId(usePage().props);
    const [conversation, setConversation] = useState<Conversation | null>(null);
    const [failure, setFailure] = useState<Failure>(null);
    const [body, setBody] = useState('');
    const [error, setError] = useState<string | null>(null);
    const [sending, setSending] = useState(false);
    const [confirming, setConfirming] = useState(false);
    const waiting = conversation !== null && awaitsAnswer(conversation.messages);

    const reload = useCallback(() => {
        loadConversation().then(
            (loaded) => {
                setConversation((current) => refreshConversation(current, loaded));
                setFailure(null);
            },
            (problem: unknown) => setFailure(failureOf(problem)),
        );
    }, []);
    useEffect(reload, [reload]);
    useEffect(() => {
        if (failure === 'off') return;
        const every = waiting ? WAITING_RELOAD_MS : liveEnabled ? LIVE_RELOAD_MS : RELOAD_MS;
        const timer = window.setInterval(reload, every);
        return () => window.clearInterval(timer);
    }, [reload, failure, waiting, liveEnabled]);

    const add = useCallback((message: AgentMessage) => {
        setConversation((current) =>
            current ? { ...current, messages: addAgentMessage(current.messages, message) } : current,
        );
    }, []);
    const onEvent = useCallback(
        (payload: unknown) => {
            const message = parseAgentMessage(payload);
            if (message) add(message);
        },
        [add],
    );
    const loadOlder = () => {
        const first = conversation?.messages[0];
        if (!first) return;
        loadConversation(first.id).then(
            (older) => setConversation((current) => (current ? addOlderAgentMessages(current, older) : current)),
            (problem: unknown) => setFailure(failureOf(problem)),
        );
    };
    const submit = (event: FormEvent) => {
        event.preventDefault();
        setSending(true);
        const sent = body;
        sendToAgent(sent)
            .then((message) => {
                add(message);
                setBody(clearSent(sent));
                setError(null);
            })
            .catch((problem: unknown) =>
                setError(problem instanceof CommandError ? problem.message : t('agent.loadFailed')),
            )
            .finally(() => setSending(false));
    };
    const clear = () => {
        clearConversation().then(
            () => {
                setConversation({ messages: [], more: false });
                setConfirming(false);
                setError(null);
            },
            (problem: unknown) => setError(problem instanceof CommandError ? problem.message : t('agent.loadFailed')),
        );
    };

    if (failure === 'off') return <p className="text-zinc-600 dark:text-zinc-300">{t('agent.off')}</p>;
    return (
        <div className="flex h-full flex-col gap-3" data-agent-conversation>
            {liveEnabled && me !== null && (
                <LiveChannel channel={channelOf(me)} event={AGENT_EVENT} onEvent={onEvent} />
            )}
            <h2 className="font-semibold">{t('agent.title')}</h2>
            <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('agent.intro')}</p>
            {failure === 'failed' && <Alert>{t('agent.loadFailed')}</Alert>}
            {conversation === null ? (
                failure === null && <p className="text-zinc-600 dark:text-zinc-300">{t('agent.loading')}</p>
            ) : conversation.messages.length === 0 ? (
                <p className="text-zinc-600 dark:text-zinc-300">{t('agent.empty')}</p>
            ) : (
                <ol className="flex flex-col gap-2" aria-label={t('agent.title')}>
                    {conversation.more && (
                        <li>
                            <ActionButton
                                uiId="agent.older"
                                label={t('agent.older')}
                                onPress={loadOlder}
                                className="rounded px-2 py-1 text-xs underline hover:bg-zinc-100 dark:hover:bg-zinc-800"
                            />
                        </li>
                    )}
                    {conversation.messages.map((message) => (
                        <li key={message.id}>
                            <MessageView message={message} />
                        </li>
                    ))}
                </ol>
            )}
            {waiting && (
                <p role="status" className="text-sm text-zinc-700 dark:text-zinc-300">
                    {t('agent.waiting')}
                </p>
            )}
            <ProposalCards space={null} version={conversation?.messages.at(-1)?.id ?? 0} />
            <form onSubmit={submit} className="mt-auto flex flex-col gap-1">
                <div className="flex gap-2">
                    <Field
                        uiId="agent.body"
                        id="agent.body"
                        label={t('agent.message')}
                        error={error}
                        errorId="agent.body-error"
                        value={body}
                        onChange={(event) => setBody(event.currentTarget.value)}
                        required
                        className="min-w-0 flex-1 rounded border border-zinc-300 px-2 py-1 dark:border-zinc-600 dark:bg-zinc-800"
                    />
                    <ActionButton
                        uiId="agent.send"
                        label={t('agent.send')}
                        type="submit"
                        disabledReason={sending ? t('agent.loading') : null}
                        className={`${primaryAction} px-3 py-1`}
                    />
                </div>
                <FieldError id="agent.body-error" error={error} className="text-xs" />
            </form>
            {conversation !== null && conversation.messages.length > 0 && (
                <div className="flex flex-wrap gap-2">
                    {confirming ? (
                        <>
                            <ActionButton
                                uiId="agent.clear-confirm"
                                label={t('agent.clearConfirm')}
                                onPress={clear}
                                className="inline-flex items-center rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600"
                            />
                            <ActionButton
                                uiId="agent.clear-cancel"
                                label={t('agent.clearCancel')}
                                onPress={() => setConfirming(false)}
                                className="inline-flex items-center py-1 text-sm underline"
                            />
                        </>
                    ) : (
                        <ActionButton
                            uiId="agent.clear"
                            label={t('agent.clear')}
                            onPress={() => setConfirming(true)}
                            className="inline-flex items-center py-1 text-sm underline"
                        />
                    )}
                </div>
            )}
        </div>
    );
}

function MessageView({ message }: { message: AgentMessage }) {
    const at = new Date(message.at);
    return (
        <article className="flex flex-col" data-agent-message={message.id} data-from-agent={message.fromAgent}>
            <span className="text-xs text-zinc-600 dark:text-zinc-300">
                <span className="font-semibold">{message.fromAgent ? t('agent.agent') : t('agent.you')}</span>{' '}
                <time dateTime={message.at}>
                    {Number.isNaN(at.getTime())
                        ? message.at
                        : at.toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' })}
                </time>
            </span>
            <p className="break-words whitespace-pre-wrap">{message.body}</p>
        </article>
    );
}
