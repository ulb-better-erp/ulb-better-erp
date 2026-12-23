import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';

import { t } from '../i18n';
import RefText from '../references/RefText';
import { ActionButton, Alert, Field, FieldError } from '../ui/controls';
import { clearSent } from '../ui/fields';
import {
    addOlderToThread,
    addToThread,
    failureOf,
    loadThread,
    loadTimeline,
    postMessage,
    refreshThread,
    type Thread,
} from './chatApi';
import { addMessage, addOlder, parseMessage, position, refresh, type ChatMessage, type Timeline } from './chatTimeline';
import { LiveChannel, useLiveEnabled } from './live';
import type { ChatTarget } from './chat';
import {
    SLASH_COMMANDS,
    matching,
    mentionedIds,
    parseSlash,
    prefillOn,
    prefillText,
    replaceToken,
    storePrefill,
    tokenAt,
    type Person,
    type SlashCommand,
    type Token,
} from './chatInput';
import { loadMembers, loadMentions, markRead, markedRead, unread, type Mention } from './chatMentions';
import { primaryAction } from '../ui/surfaces';
import AgentConversation from './AgentConversation';
import ProposalCards from './ProposalCards';

const storage = () => window.localStorage;

/** Mentions are reloaded on this timer. */
const MENTIONS_RELOAD_MS = 60_000;

/** The `/` actions and what each does, as `/hilfe` lists them. */
const HELP = [
    [SLASH_COMMANDS[0], 'chat.help.raum'],
    [SLASH_COMMANDS[1], 'chat.help.thread'],
    [SLASH_COMMANDS[2], 'chat.help.threadID'],
    [SLASH_COMMANDS[3], 'chat.help.hilfe'],
] as const;

/** Turns a slash action into a change of the column. */
type OnCommand = (command: SlashCommand) => void;

/** Without live delivery the chat reloads on this timer (local and CI). */
const RELOAD_MS = 15_000;

/**
 * With live delivery it still reloads, slowly: a reader who may not subscribe (RCH-02, sees the
 * space but not the persons of its team) gets new messages this way.
 */
const LIVE_RELOAD_MS = 60_000;

/** The broadcast event of a new message, as the bundle names it. */
export const MESSAGE_EVENT = '.chat.message';

/**
 * The content of the chat column (CHT-01): the space chat with threads as expandable blocks, or,
 * on an artifact's page, that artifact's thread. New messages arrive over the space's channel.
 */
/**
 * `shown` is false while the column is collapsed (its content is `hidden`): the switch is then not
 * rendered, because the headless host cannot see a hidden ancestor (headless.spec.ts). The state stays.
 */
export default function ChatPanel({ target, shown = true }: { target: ChatTarget | null; shown?: boolean }) {
    const [agent, setAgent] = useState(false);
    return (
        <div className="flex h-full flex-col gap-3">
            {shown && (
                <div className="flex flex-wrap gap-2" role="group" aria-label={t('chat.mode')}>
                    <ActionButton
                        uiId="chat.mode:space"
                        label={t('chat.modeSpace')}
                        aria-pressed={!agent}
                        onPress={() => setAgent(false)}
                        className={pressable(!agent)}
                    />
                    <ActionButton
                        uiId="chat.mode:agent"
                        label={t('agent.open')}
                        aria-pressed={agent}
                        onPress={() => setAgent(true)}
                        className={pressable(agent)}
                    />
                </div>
            )}
            {agent ? <AgentConversation /> : <SpaceColumn target={target} />}
        </div>
    );
}

function SpaceColumn({ target }: { target: ChatTarget | null }) {
    if (target === null)
        return (
            <div className="flex flex-col gap-3">
                <Mentions />
                <p className="text-zinc-600 dark:text-zinc-300">{t('chat.noSpace')}</p>
            </div>
        );
    return <ChatColumn key={`${target.spaceId}:${target.artifact ?? ''}`} target={target} />;
}

/**
 * The column for one space (CHT-04): the space chat or a thread, a quick switch between them and the
 * shown artifact's thread, the artifact's reference prefilled (switchable), and the `/` actions.
 */
/** A switch button; reuses colours the app already ships so the CSS budget (DS-PERF-01) holds. */
function pressable(pressed: boolean): string {
    const base = 'inline-flex items-center rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600';
    return pressed ? `${base} bg-zinc-200 dark:bg-zinc-700` : base;
}

function ChatColumn({ target }: { target: ChatTarget }) {
    const [view, setView] = useState<string | null>(target.thread);
    const [help, setHelp] = useState(false);
    const [notice, setNotice] = useState<string | null>(null);
    const [prefill, setPrefill] = useState(() => prefillOn(storage()));
    const artifact = target.artifact;
    const open = (thread: string | null) => {
        setView(thread);
        setNotice(null);
    };
    const onCommand: OnCommand = (command) => {
        setHelp(false);
        if (command.kind === 'space') open(null);
        else if (command.kind === 'thread') {
            const thread = command.artifact ?? artifact;
            if (thread === null) setNotice(t('chat.noArtifact'));
            else open(thread);
        } else if (command.kind === 'help') setHelp(true);
        else setNotice(t('chat.unknownCommand', { name: command.name }));
    };
    const toggle = () => {
        storePrefill(storage(), !prefill);
        setPrefill(!prefill);
    };
    return (
        <div className="flex h-full flex-col gap-3">
            <Mentions />
            {(artifact !== null || view !== null) && (
                <div className="flex flex-wrap gap-2" role="group" aria-label={t('chat.switch')}>
                    <ActionButton
                        uiId="chat.view:space"
                        label={t('chat.spaceChat')}
                        aria-pressed={view === null}
                        onPress={() => open(null)}
                        className={pressable(view === null)}
                    />
                    {[...new Set([artifact, view].filter((thread): thread is string => thread !== null))].map(
                        (thread) => (
                            <ActionButton
                                key={thread}
                                uiId={`chat.view:${thread}`}
                                label={t('chat.thread', { artifact: thread })}
                                aria-pressed={view === thread}
                                onPress={() => open(thread)}
                                className={pressable(view === thread)}
                            />
                        ),
                    )}
                </div>
            )}
            {artifact !== null && view === null && (
                <ActionButton
                    uiId="chat.prefill"
                    label={t('chat.prefill', { artifact })}
                    checked={prefill}
                    onPress={toggle}
                    className="inline-flex items-center gap-2 self-start py-0.5 text-sm underline"
                />
            )}
            {help && (
                <div role="status" className="text-sm">
                    <p>{t('chat.helpTitle')}</p>
                    <ul className="list-disc pl-6">
                        {HELP.map(([command, text]) => (
                            <li key={command}>
                                <code>{command}</code> {t(text)}
                            </li>
                        ))}
                    </ul>
                </div>
            )}
            {notice !== null && (
                <p role="status" className="text-sm text-zinc-700 dark:text-zinc-300">
                    {notice}
                </p>
            )}
            {view === null && <ProposalCards space={target.spaceId} />}
            {view === null ? (
                <SpaceChat
                    spaceId={target.spaceId}
                    initial={prefillText(artifact, prefill)}
                    artifact={artifact}
                    onCommand={onCommand}
                />
            ) : (
                <ThreadView
                    key={view}
                    spaceId={target.spaceId}
                    artifact={view}
                    references={artifact === null ? [] : [artifact]}
                    onCommand={onCommand}
                />
            )}
        </div>
    );
}

/** The signed-in person's mentions (CHT-05): a count of the unread ones that opens the list. */
function Mentions() {
    const [mentions, setMentions] = useState<Mention[]>([]);
    const [open, setOpen] = useState(false);
    const reload = useCallback(() => {
        loadMentions().then(setMentions, () => undefined);
    }, []);
    useEffect(() => {
        reload();
        const timer = window.setInterval(reload, MENTIONS_RELOAD_MS);
        return () => window.clearInterval(timer);
    }, [reload]);
    const count = unread(mentions);
    if (mentions.length === 0) return null;
    return (
        <div data-chat-mentions={count}>
            <ActionButton
                uiId="chat.mentions"
                label={count === 0 ? t('chat.mentionsNone') : t('chat.mentionsUnread', { count: String(count) })}
                expanded={open}
                onPress={() => setOpen(!open)}
                className="inline-flex items-center rounded px-2 py-1 text-sm font-semibold hover:bg-zinc-100 dark:hover:bg-zinc-800"
            />
            {open && (
                <ul aria-label={t('chat.mentions')} className="mt-2 flex flex-col gap-2">
                    {mentions.map((mention) => (
                        <li
                            key={mention.id}
                            data-chat-mention={mention.id}
                            className="rounded-md border border-zinc-300 p-2 text-sm dark:border-zinc-600"
                        >
                            <p className="text-xs text-zinc-600 dark:text-zinc-300">
                                {t('chat.mentionIn', {
                                    author: mention.message.author ?? t('chat.someone'),
                                    space: mention.space,
                                })}
                            </p>
                            <p className="break-words">
                                <RefText text={mention.message.body} />
                            </p>
                            {!mention.read && (
                                <ActionButton
                                    uiId={`chat.mentionRead:${mention.id}`}
                                    label={t('chat.markRead')}
                                    onPress={() => {
                                        markRead(mention.id).then(
                                            () => setMentions((current) => markedRead(current, mention.id)),
                                            () => undefined,
                                        );
                                    }}
                                    className="inline-flex items-center py-1 text-xs underline"
                                />
                            )}
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}

type Failure = 'off' | 'failed' | null;

function useLive(spaceId: number, reload: () => void, onMessage: (message: ChatMessage) => void, off: boolean) {
    const liveEnabled = useLiveEnabled();
    useEffect(() => {
        // Switched off: nothing to reload until the page changes.
        if (off) return;
        const timer = window.setInterval(reload, liveEnabled ? LIVE_RELOAD_MS : RELOAD_MS);
        return () => window.clearInterval(timer);
    }, [reload, off, liveEnabled]);
    const onEvent = useCallback(
        (payload: unknown) => {
            const message = parseMessage(payload);
            if (message) onMessage(message);
        },
        [onMessage],
    );
    return liveEnabled && !off ? (
        <LiveChannel channel={`spaces.${spaceId}.chat`} event={MESSAGE_EVENT} onEvent={onEvent} />
    ) : null;
}

function Notice({ failure }: { failure: Failure }) {
    if (failure === 'off') return <p className="text-zinc-600 dark:text-zinc-300">{t('chat.off')}</p>;
    if (failure === 'failed') return <Alert>{t('chat.loadFailed')}</Alert>;
    return null;
}

function Older({ uiId, onPress }: { uiId: string; onPress: () => void }) {
    return (
        <li>
            <ActionButton
                uiId={uiId}
                label={t('chat.older')}
                onPress={onPress}
                className="rounded px-2 py-1 text-xs underline hover:bg-zinc-100 dark:hover:bg-zinc-800"
            />
        </li>
    );
}

function SpaceChat({
    spaceId,
    initial,
    artifact,
    onCommand,
}: {
    spaceId: number;
    /** The input's starting text: the shown artifact's reference when prefilling is on (CHT-04). */
    initial: string;
    artifact: string | null;
    onCommand: OnCommand;
}) {
    const [timeline, setTimeline] = useState<Timeline | null>(null);
    const [failure, setFailure] = useState<Failure>(null);
    const [open, setOpen] = useState<string | null>(null);
    const reload = useCallback(() => {
        loadTimeline(spaceId).then(
            (loaded) => {
                setTimeline((current) => refresh(current, loaded));
                setFailure(null);
            },
            (error: unknown) => setFailure(failureOf(error)),
        );
    }, [spaceId]);
    useEffect(reload, [reload]);
    const onMessage = useCallback((message: ChatMessage) => {
        setTimeline((current) => (current ? addMessage(current, message) : current));
    }, []);
    const loadOlder = () => {
        const first = timeline?.entries[0];
        if (!first) return;
        loadTimeline(spaceId, position(first)).then(
            (older) => setTimeline((current) => (current ? addOlder(current, older) : current)),
            (error: unknown) => setFailure(failureOf(error)),
        );
    };
    const live = useLive(spaceId, reload, onMessage, failure === 'off');
    if (failure === 'off') return <Notice failure={failure} />;

    return (
        <div className="flex h-full flex-col gap-3" data-chat-space={spaceId}>
            {live}
            <Notice failure={failure} />
            {timeline === null ? (
                failure === null && <p className="text-zinc-600 dark:text-zinc-300">{t('chat.loading')}</p>
            ) : timeline.entries.length === 0 ? (
                <p className="text-zinc-600 dark:text-zinc-300">{t('chat.empty')}</p>
            ) : (
                <ol className="flex flex-col gap-2" aria-label={t('chat.title')}>
                    {timeline.more && <Older uiId="chat.older" onPress={loadOlder} />}
                    {timeline.entries.map((entry) =>
                        entry.kind === 'message' ? (
                            <li key={`m${entry.id}`}>
                                <MessageView message={entry} />
                            </li>
                        ) : (
                            <li key={`t${entry.artifact}`} data-chat-thread={entry.artifact}>
                                <ThreadBlock
                                    spaceId={spaceId}
                                    artifact={entry.artifact}
                                    count={entry.count}
                                    last={entry.last}
                                    open={open === entry.artifact}
                                    onToggle={() => setOpen(open === entry.artifact ? null : entry.artifact)}
                                    onPosted={onMessage}
                                />
                            </li>
                        ),
                    )}
                </ol>
            )}
            <Composer
                key={initial}
                spaceId={spaceId}
                thread={null}
                initial={initial}
                references={[
                    ...new Set([
                        ...(artifact === null ? [] : [artifact]),
                        ...(timeline?.entries ?? []).flatMap((entry) =>
                            entry.kind === 'thread' ? [entry.artifact] : [],
                        ),
                    ]),
                ]}
                onCommand={onCommand}
                onSent={onMessage}
            />
        </div>
    );
}

function ThreadBlock({
    spaceId,
    artifact,
    count,
    last,
    open,
    onToggle,
    onPosted,
}: {
    spaceId: number;
    artifact: string;
    count: number;
    last: ChatMessage;
    open: boolean;
    onToggle: () => void;
    onPosted: (message: ChatMessage) => void;
}) {
    // The button's name is its visible text (WCAG 2.5.3); the state is `aria-expanded`.
    const label = `${t('chat.thread', { artifact })} · ${
        count === 1 ? t('chat.threadOne') : t('chat.threadCount', { count: String(count) })
    }`;
    return (
        <div className="rounded-md border border-zinc-300 dark:border-zinc-600">
            <ActionButton
                uiId={`chat.thread:${artifact}`}
                label={label}
                expanded={open}
                onPress={onToggle}
                className="w-full p-2 text-left font-semibold hover:bg-zinc-100 dark:hover:bg-zinc-800"
            />
            {open ? (
                <div className="border-t border-zinc-300 p-2 dark:border-zinc-600">
                    <ThreadView spaceId={spaceId} artifact={artifact} references={[artifact]} onPosted={onPosted} />
                </div>
            ) : (
                <p className="line-clamp-2 px-2 pb-2 text-zinc-700 dark:text-zinc-300">
                    {last.author ?? t('chat.someone')}: {last.body}
                </p>
            )}
        </div>
    );
}

function ThreadView({
    spaceId,
    artifact,
    references,
    onCommand,
    onPosted,
}: {
    spaceId: number;
    artifact: string;
    /** IDs offered after `#`. */
    references: string[];
    /** The column's `/` actions; a thread inside a block of the space chat has none. */
    onCommand?: OnCommand;
    /** The space chat around an expanded block: its block counts the new message too. */
    onPosted?: (message: ChatMessage) => void;
}) {
    const [thread, setThread] = useState<Thread | null>(null);
    const [failure, setFailure] = useState<Failure>(null);
    const reload = useCallback(() => {
        loadThread(spaceId, artifact).then(
            (loaded) => {
                setThread((current) => refreshThread(current, loaded));
                setFailure(null);
            },
            (error: unknown) => setFailure(failureOf(error)),
        );
    }, [spaceId, artifact]);
    useEffect(reload, [reload]);
    const onMessage = useCallback((message: ChatMessage) => {
        setThread((current) => (current ? addToThread(current, message) : current));
    }, []);
    const loadOlder = () => {
        const first = thread?.messages[0];
        if (!first) return;
        loadThread(spaceId, artifact, first.id).then(
            (older) => setThread((current) => (current ? addOlderToThread(current, older) : current)),
            (error: unknown) => setFailure(failureOf(error)),
        );
    };
    const live = useLive(spaceId, reload, onMessage, failure === 'off');
    if (failure === 'off') return <Notice failure={failure} />;

    return (
        <div className="flex flex-col gap-2" data-chat-open-thread={artifact}>
            {live}
            <h3 className="font-semibold">{t('chat.thread', { artifact })}</h3>
            <Notice failure={failure} />
            {thread === null ? (
                failure === null && <p className="text-zinc-600 dark:text-zinc-300">{t('chat.loading')}</p>
            ) : thread.messages.length === 0 ? (
                <p className="text-zinc-600 dark:text-zinc-300">{t('chat.empty')}</p>
            ) : (
                <ol className="flex flex-col gap-2" aria-label={t('chat.thread', { artifact })}>
                    {thread.more && <Older uiId={`chat.older:${artifact}`} onPress={loadOlder} />}
                    {thread.messages.map((message) => (
                        <li key={message.id}>
                            <MessageView message={message} />
                        </li>
                    ))}
                </ol>
            )}
            <Composer
                spaceId={spaceId}
                thread={artifact}
                initial=""
                references={references}
                onCommand={onCommand}
                onSent={(message) => {
                    onMessage(message);
                    onPosted?.(message);
                }}
            />
        </div>
    );
}

function MessageView({ message }: { message: ChatMessage }) {
    const at = new Date(message.at);
    return (
        <article className="flex flex-col" data-chat-message={message.id}>
            <span className="text-xs text-zinc-600 dark:text-zinc-300">
                <span className="font-semibold">{message.author ?? t('chat.someone')}</span>{' '}
                <time dateTime={message.at}>
                    {Number.isNaN(at.getTime())
                        ? message.at
                        : at.toLocaleString('de-DE', {
                              dateStyle: 'short',
                              timeStyle: 'short',
                          })}
                </time>
            </span>
            <p className="break-words whitespace-pre-wrap">
                <RefText text={message.body} />
            </p>
        </article>
    );
}

function Composer({
    spaceId,
    thread,
    initial,
    references,
    onCommand,
    onSent,
}: {
    spaceId: number;
    thread: string | null;
    initial: string;
    /** IDs offered after `#` (CHT-05). */
    references: string[];
    onCommand?: OnCommand;
    onSent: (message: ChatMessage) => void;
}) {
    const [body, setBody] = useState(initial);
    const [caret, setCaret] = useState(initial.length);
    const [error, setError] = useState<string | null>(null);
    const [sending, setSending] = useState(false);
    const [people, setPeople] = useState<Person[] | null>(null);
    const [chosen, setChosen] = useState<Person[]>([]);
    const place = useRef<number | null>(null);
    const fieldId = thread === null ? 'chat.body' : `chat.body:${thread}`;
    const label = thread === null ? t('chat.message') : t('chat.reply', { artifact: thread });
    const token: Token | null = tokenAt(body, caret);
    useEffect(() => {
        if (token?.trigger === '@' && people === null) loadMembers(spaceId).then(setPeople, () => setPeople([]));
    }, [token?.trigger, people, spaceId]);
    useEffect(() => {
        if (place.current === null) return;
        const input = document.getElementById(fieldId) as HTMLInputElement | null;
        input?.focus();
        input?.setSelectionRange(place.current, place.current);
        place.current = null;
    });
    const suggestions: {
        key: string;
        label: string;
        insert: string;
        person?: Person;
    }[] =
        token === null
            ? []
            : token.trigger === '#'
              ? matching(token.query, references).map((id) => ({
                    key: id,
                    label: id,
                    insert: id,
                }))
              : (people ?? [])
                    .filter((person) => matching(token.query, [person.name]).length > 0)
                    .slice(0, 8)
                    .map((person) => ({
                        key: String(person.id),
                        label: `@${person.name}`,
                        insert: `@${person.name}`,
                        person,
                    }));
    const choose = (insert: string, person?: Person) => {
        if (token === null) return;
        const next = replaceToken(body, token, caret, insert);
        setBody(next.text);
        setCaret(next.caret);
        place.current = next.caret;
        if (person) setChosen((current) => [...current, person]);
    };
    const submit = (event: FormEvent) => {
        event.preventDefault();
        const command = onCommand ? parseSlash(body) : null;
        if (command !== null && onCommand) {
            setBody(clearSent(body));
            setError(null);
            onCommand(command);
            return;
        }
        setSending(true);
        const sent = body;
        postMessage(spaceId, sent, thread, mentionedIds(sent, chosen))
            .then((answer) => {
                if ('message' in answer) {
                    onSent(answer.message);
                    setBody(clearSent(sent));
                    setCaret(0);
                    setChosen([]);
                    setError(null);
                } else {
                    setError(answer.error);
                }
            })
            .catch(() => setError(t('chat.loadFailed')))
            .finally(() => setSending(false));
    };
    return (
        <form onSubmit={submit} className="mt-auto flex flex-col gap-1">
            <div className="flex gap-2">
                <Field
                    uiId={fieldId}
                    id={fieldId}
                    label={label}
                    error={error}
                    errorId={thread === null ? 'chat.body-error' : `chat.body-error:${thread}`}
                    value={body}
                    onChange={(event) => {
                        setBody(event.currentTarget.value);
                        setCaret(event.currentTarget.selectionStart ?? event.currentTarget.value.length);
                    }}
                    onSelect={(event) => setCaret(event.currentTarget.selectionStart ?? body.length)}
                    required
                    className="min-w-0 flex-1 rounded border border-zinc-300 px-2 py-1 dark:border-zinc-600 dark:bg-zinc-800"
                />
                <ActionButton
                    uiId={thread === null ? 'chat.send' : `chat.send:${thread}`}
                    label={t('chat.send')}
                    type="submit"
                    disabledReason={sending ? t('chat.loading') : null}
                    className={`${primaryAction} px-3 py-1`}
                />
            </div>
            {suggestions.length > 0 && (
                <ul aria-label={t('chat.suggestions')} className="flex flex-wrap gap-1">
                    {suggestions.map((suggestion) => (
                        <li key={suggestion.key}>
                            <ActionButton
                                uiId={`chat.suggest:${thread ?? 'space'}.${suggestion.key}`}
                                label={suggestion.label}
                                onPress={() => choose(suggestion.insert, suggestion.person)}
                                className="inline-flex items-center rounded border border-zinc-300 px-2 py-0.5 text-sm hover:bg-zinc-100 dark:border-zinc-600 dark:hover:bg-zinc-800"
                            />
                        </li>
                    ))}
                </ul>
            )}
            <FieldError
                id={thread === null ? 'chat.body-error' : `chat.body-error:${thread}`}
                error={error}
                className="text-xs"
            />
        </form>
    );
}
