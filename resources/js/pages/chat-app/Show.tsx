import { Head, usePage } from '@inertiajs/react';
import { useCallback, useEffect, useRef, useState } from 'react';

import { fresh, permissionOf, remember } from '../../chatApp/notify';
import { t } from '../../i18n';
import { chatTargetOf, storeChatSpace, storedChatSpace, type ChatTarget } from '../../shell/chat';
import ChatPanel from '../../shell/ChatPanel';
import { loadMentions } from '../../shell/chatMentions';
import { spacesOf } from '../../shell/props';
import { ActionAnchor, ActionButton, Select } from '../../ui/controls';
import LegalLinks from '../../shell/LegalLinks';
import ZoneBand from '../../shell/ZoneBand';
import { canvas, panel, sheet } from '../../ui/surfaces';

/** New mentions are looked for on this timer while the app runs. */
const NOTIFY_MS = 30_000;

const api = () => (typeof Notification === 'undefined' ? undefined : Notification);

// The chat alone (CHT-11.2): the person's spaces, the space chat, threads and the conversation with
// the agent (the same column the platform shows). Nothing else of the platform is in this window.
export default function Show() {
    const { props } = usePage();
    const spaces = spacesOf(props);
    const stored = storedChatSpace(window.localStorage);
    const initial = chatTargetOf(
        {},
        stored,
        spaces.map((space) => space.id),
    );
    const [spaceId, setSpaceId] = useState<number | null>(initial?.spaceId ?? null);
    const target: ChatTarget | null = spaceId === null ? null : { spaceId, thread: null, artifact: null };
    const choose = (value: string) => {
        const id = Number(value);
        setSpaceId(id);
        storeChatSpace(window.localStorage, id);
    };

    return (
        <div className={`flex h-dvh flex-col ${canvas}`}>
            <Head title={t('chatApp.title')} />
            <ZoneBand />
            <header
                className={`flex flex-wrap items-center gap-3 border-b border-zinc-200 p-3 dark:border-zinc-700 ${panel}`}
            >
                <h1 className="text-lg font-semibold">{t('chatApp.title')}</h1>
                {spaces.length > 0 && (
                    <Select
                        uiId="chat-app.space"
                        label={t('chatApp.space')}
                        value={String(spaceId ?? '')}
                        onChange={(event) => choose(event.target.value)}
                        options={spaces.map((space) => ({ value: String(space.id), label: space.name }))}
                        className="rounded border border-zinc-300 px-2 py-1 dark:border-zinc-600 dark:bg-zinc-900"
                    />
                )}
                <Notifications />
                <ActionAnchor
                    uiId="chat-app.platform"
                    label={t('chatApp.openPlatform')}
                    href="/"
                    target="_blank"
                    rel="noopener"
                    className="ml-auto inline-flex py-1 underline"
                />
            </header>
            <main className={`min-h-0 flex-1 overflow-y-auto text-sm ${sheet}`} tabIndex={0}>
                <ChatPanel target={target} />
            </main>
            <footer className={`flex flex-wrap gap-2 border-t border-zinc-200 px-2 dark:border-zinc-700 ${panel}`}>
                <LegalLinks />
            </footer>
        </div>
    );
}

/**
 * The desktop notification for new mentions (CHT-11.4): asked for by a button, never on start; it fires
 * while the app runs and only for mentions that arrive after it was opened.
 */
function Notifications() {
    const [permission, setPermission] = useState(() => permissionOf(api()));
    const [asked, setAsked] = useState(false);
    const known = useRef<Set<number> | null>(null);
    const poll = useCallback(() => {
        loadMentions().then(
            (mentions) => {
                const arrived = fresh(known.current, mentions);
                known.current = remember(mentions);
                if (permissionOf(api()) !== 'granted') return;
                for (const mention of arrived)
                    new Notification(
                        t('chatApp.mentionTitle', {
                            author: mention.message.author ?? t('chat.someone'),
                            space: mention.space,
                        }),
                        // No message text: the system keeps notifications after the app closes (V2 data on shared desktops).
                        { tag: `mention-${mention.id}` },
                    );
            },
            () => undefined,
        );
    }, []);
    useEffect(() => {
        poll();
        const timer = window.setInterval(poll, NOTIFY_MS);
        return () => window.clearInterval(timer);
    }, [poll]);

    if (permission === 'unsupported') return null;
    if (permission === 'granted') return <span className="text-sm">{t('chatApp.notifyOn')}</span>;
    // Where the browser blocks them the button stays (a blocked site can only be freed in the browser's
    // settings); the state of the page is the same in every browser, so it is a text after the press.
    return (
        <>
            <ActionButton
                uiId="chat-app.notify"
                label={t('chatApp.notify')}
                onPress={() => {
                    void api()
                        ?.requestPermission()
                        .then(() => {
                            setAsked(true);
                            setPermission(permissionOf(api()));
                        });
                }}
                className="inline-flex items-center rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600"
            />
            {asked && permission === 'denied' && <span className="text-sm">{t('chatApp.notifyDenied')}</span>}
        </>
    );
}
