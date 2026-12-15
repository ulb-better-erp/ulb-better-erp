import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import { command } from '../http/command';
import { t, type TextKey } from '../i18n';
import { ActionButton, ActionOption, Field } from '../ui/controls';
import { uiKey, uiRegistry } from '../ui/registry';
import {
    GROUPS,
    entriesOf,
    itemsOf,
    move,
    rank,
    serverText,
    type PaletteEntry,
    type PaletteGroup,
    type SearchGroup,
} from './palette';
import { navigation } from './navigation';
import { bundleEntriesOf, spacesOf } from './props';
import { SHORTCUTS, listen } from './shortcuts';

const HEADINGS: Record<PaletteGroup, TextKey> = {
    commands: 'palette.commands',
    pages: 'palette.pages',
    items: 'palette.items',
};

/** Wait after the last key before the server is asked, so typing a word sends one request. */
const SEARCH_DELAY_MS = 150;

const ROW = 'flex items-center gap-2 rounded-md px-3 py-1.5';
const OPTION = `${ROW} hover:bg-zinc-100 dark:hover:bg-zinc-800`;
const ACTIVE = `${ROW} bg-sky-100 font-semibold text-sky-900 dark:bg-sky-950 dark:text-sky-100`;

const optionId = (entry: PaletteEntry) => `palette-${uiKey(entry.key)}`;

const mac = () => /mac/i.test(navigator.platform);

/** The page's actions as the registry has them now, before the dialog makes the page inert. */
function pageEntries(props: Parameters<typeof spacesOf>[0]): PaletteEntry[] {
    const actions = uiRegistry.actions.list();
    const shown = new Map(
        actions.map(({ spec, element }) => [
            spec.id,
            element !== null &&
                element.isConnected &&
                (element.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true }) ?? true),
        ]),
    );
    return entriesOf(
        actions.map(({ spec }) => spec),
        (id) => shown.get(id) === true,
        { on: t('palette.on'), off: t('palette.off') },
        [
            ...navigation.map((entry) => ({ label: t(entry.label), href: entry.href })),
            ...bundleEntriesOf(props),
            ...spacesOf(props).map((space) => ({ label: space.name, href: space.href })),
        ],
    );
}

/**
 * The command palette (#285, okf/design/components/command-palette.md): Ctrl+K or Cmd+K from every page, or the button
 * in the top bar. One field finds commands (the page's actions and settings), pages and records; Enter runs
 * the active one. A native modal `<dialog>` (DS-CMP-04) with the APG combobox pattern.
 */
export default function Palette() {
    const { props } = usePage();
    const dialog = useRef<HTMLDialogElement>(null);
    const [open, setOpen] = useState(false);
    const [input, setInput] = useState('');
    const [entries, setEntries] = useState<PaletteEntry[]>([]);
    const [items, setItems] = useState<PaletteEntry[]>([]);
    const [failed, setFailed] = useState(false);
    const [active, setActive] = useState(0);

    const show = (text: string) => {
        setEntries(pageEntries(props));
        setItems([]);
        setFailed(false);
        setInput(text);
        setActive(0);
        setOpen(true);
        if (dialog.current?.open !== true) dialog.current?.showModal();
    };
    const showRef = useRef(show);
    showRef.current = show;
    useEffect(() => listen(window, (id) => showRef.current(id === 'paletteCommands' ? '> ' : '')), []);

    useEffect(() => {
        const text = open ? serverText(input) : null;
        if (text === null) {
            setItems([]);
            return;
        }
        let current = true;
        setFailed(false);
        const timer = window.setTimeout(() => {
            command('GET', `/api/search?q=${encodeURIComponent(text)}`)
                .then((answer) => {
                    if (current) setItems(itemsOf(answer as SearchGroup[]));
                })
                .catch(() => {
                    if (current) setFailed(true);
                });
        }, SEARCH_DELAY_MS);
        return () => {
            current = false;
            window.clearTimeout(timer);
        };
    }, [input, open]);

    const shown = rank([...entries, ...items], input);
    const selected = shown[Math.max(0, Math.min(active, shown.length - 1))];

    const run = (entry: PaletteEntry) => {
        dialog.current?.close();
        if ('visit' in entry.target) router.visit(entry.target.visit);
        // The registered element itself, as the bridge presses it: the real event path.
        else (uiRegistry.actions.find(entry.target.press)?.element as HTMLElement | null)?.click();
    };

    const keys = t(mac() ? 'palette.keysMac' : 'palette.keys');
    return (
        <>
            <ActionButton
                uiId="shell.palette"
                label={`${t('palette.open')} ${keys}`}
                aria-haspopup="dialog"
                aria-keyshortcuts={SHORTCUTS.map((shortcut) => shortcut.aria).join(' ')}
                expanded={open}
                onPress={() => show('')}
                className="flex items-center gap-2 rounded-md border border-zinc-300 px-3 py-1.5 hover:bg-zinc-100 dark:border-zinc-600 dark:hover:bg-zinc-800"
            >
                <span>{t('palette.open')}</span> <kbd className="text-sm text-zinc-600 dark:text-zinc-400">{keys}</kbd>
            </ActionButton>
            <dialog
                ref={dialog}
                onClose={() => setOpen(false)}
                aria-label={t('palette.title')}
                className="m-auto w-full max-w-md rounded-lg border border-zinc-300 bg-white p-4 text-zinc-900 backdrop:bg-black/40 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            >
                {open && (
                    <>
                        <Field
                            uiId="palette.query"
                            label={t('palette.query')}
                            type="text"
                            role="combobox"
                            aria-expanded={shown.length > 0}
                            aria-controls="palette-list"
                            aria-autocomplete="list"
                            aria-activedescendant={selected === undefined ? undefined : optionId(selected)}
                            autoComplete="off"
                            autoFocus
                            maxLength={200}
                            value={input}
                            placeholder={t('palette.placeholder')}
                            onChange={(event) => {
                                setInput(event.currentTarget.value);
                                setActive(0);
                            }}
                            onKeyDown={(event) => {
                                if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                                    event.preventDefault();
                                    setActive(
                                        move(Math.max(0, Math.min(active, shown.length - 1)), shown.length, event.key),
                                    );
                                } else if (event.key === 'Enter' && selected !== undefined) {
                                    event.preventDefault();
                                    run(selected);
                                }
                            }}
                            className="w-full min-w-0 rounded-md border border-zinc-300 bg-white px-3 py-1.5 placeholder:text-zinc-600 dark:border-zinc-600 dark:bg-zinc-900 dark:placeholder:text-zinc-400"
                        />
                        <p role="status" className="sr-only">
                            {failed
                                ? t('palette.failed')
                                : shown.length === 0
                                  ? t('palette.none')
                                  : t('palette.count', { count: String(shown.length) })}
                        </p>
                        <ul
                            id="palette-list"
                            role="listbox"
                            aria-label={t('palette.results')}
                            className="mt-3 flex flex-col gap-1"
                        >
                            {GROUPS.map((group) => {
                                const inGroup = shown.filter((entry) => entry.group === group);
                                if (inGroup.length === 0) return null;
                                return (
                                    <li key={group} role="presentation">
                                        <ul
                                            role="group"
                                            aria-labelledby={`palette-${group}`}
                                            className="flex flex-col gap-1"
                                        >
                                            <li
                                                role="presentation"
                                                id={`palette-${group}`}
                                                className="mt-3 px-3 text-xs font-semibold text-zinc-600 dark:text-zinc-400"
                                            >
                                                {t(HEADINGS[group])}
                                            </li>
                                            {inGroup.map((entry) => (
                                                <ActionOption
                                                    key={entry.key}
                                                    id={optionId(entry)}
                                                    uiId={`palette.entry:${uiKey(entry.key)}`}
                                                    label={
                                                        entry.detail === null
                                                            ? entry.label
                                                            : `${entry.label} ${entry.detail}`
                                                    }
                                                    selected={entry === selected}
                                                    onPress={() => run(entry)}
                                                    className={entry === selected ? ACTIVE : OPTION}
                                                >
                                                    <span className="flex-1">{entry.label}</span>
                                                    {entry.detail !== null && (
                                                        <span className="text-sm text-zinc-600 dark:text-zinc-400">
                                                            {entry.detail}
                                                        </span>
                                                    )}
                                                </ActionOption>
                                            ))}
                                        </ul>
                                    </li>
                                );
                            })}
                        </ul>
                    </>
                )}
            </dialog>
        </>
    );
}
