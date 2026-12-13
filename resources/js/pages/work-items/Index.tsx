import { router } from '@inertiajs/react';
import { type ReactNode, useRef, useState } from 'react';

import { t } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton } from '../../ui/controls';
import { sheet } from '../../ui/surfaces';
import {
    DETAIL_MODES,
    type DetailMode,
    detailModeOf,
    fullPagePath,
    storeDetailMode,
} from '../../work-items/detailMode';
import ShortInfo from '../../work-items/ShortInfo';
import type { WorkItemCard } from '../../work-items/types';

interface Props {
    space: { id: number; name: string };
    items: WorkItemCard[];
}

const storage = () => window.localStorage;

function pressable(pressed: boolean): string {
    const base = 'inline-flex items-center rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600';
    return pressed ? `${base} bg-zinc-200 dark:bg-zinc-700` : base;
}

// The work items of a space's team as cards (issue 22, WI-01, WI-11): a click shows the short info as a
// dialog or docked at the bottom, or the full page, as the person chose; the choice is remembered.
export default function Index({ space, items }: Props) {
    const [mode, setMode] = useState<DetailMode>(() => detailModeOf(storage()));
    const [selected, setSelected] = useState<WorkItemCard | null>(null);
    const dialog = useRef<HTMLDialogElement>(null);

    const choose = (next: DetailMode) => {
        storeDetailMode(storage(), next);
        setMode(next);
        dialog.current?.close();
        setSelected(null);
    };
    const open = (item: WorkItemCard) => {
        if (mode === 'full') {
            router.visit(fullPagePath(item.number));
            return;
        }
        setSelected(item);
        if (mode === 'quick') dialog.current?.showModal();
    };
    const close = () => {
        dialog.current?.close();
        setSelected(null);
    };

    return (
        <Page title={t('workItems.title', { space: space.name })}>
            <div role="group" aria-label={t('workItems.mode')} className="mb-4 flex flex-wrap items-center gap-2">
                <span className="text-sm">{t('workItems.mode')}</span>
                {DETAIL_MODES.map((key) => (
                    <ActionButton
                        key={key}
                        uiId={`work-items.mode:${key}`}
                        label={t(`workItems.modes.${key}`)}
                        aria-pressed={mode === key}
                        onPress={() => choose(key)}
                        className={pressable(mode === key)}
                    />
                ))}
            </div>

            {items.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('workItems.empty')}</p>
            ) : (
                <ul aria-label={t('workItems.list')} className="flex flex-col gap-2">
                    {items.map((item) => (
                        <li key={item.id}>
                            <ActionButton
                                uiId={`work-items.card:${item.id}`}
                                label={t('workItems.openCard', {
                                    ref: item.id,
                                    title: item.title,
                                    state: item.blocked
                                        ? `${item.state_label} ${t('workItems.blocked')}`
                                        : item.state_label,
                                })}
                                aria-haspopup={mode === 'quick' ? 'dialog' : undefined}
                                expanded={mode === 'full' ? undefined : selected?.id === item.id}
                                onPress={() => open(item)}
                                className="flex w-full flex-wrap items-center gap-2 rounded-md border border-zinc-300 p-2 hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
                            >
                                <span className="font-mono text-sm">{item.id}</span> <span>{item.title}</span>{' '}
                                <span className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700">
                                    {item.state_label}
                                </span>
                                {item.blocked && ' '}
                                {item.blocked && (
                                    <span className="font-semibold text-red-700 dark:text-red-300">
                                        {t('workItems.blocked')}
                                    </span>
                                )}
                            </ActionButton>
                        </li>
                    ))}
                </ul>
            )}

            <dialog
                ref={dialog}
                onClose={() => setSelected(null)}
                aria-labelledby="work-item-dialog"
                className="m-auto w-full max-w-md rounded-lg border border-zinc-300 bg-white p-4 text-zinc-900 backdrop:bg-black/40 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
            >
                {mode === 'quick' && selected !== null && (
                    <ShortInfo item={selected} headingId="work-item-dialog" onClose={close} />
                )}
            </dialog>

            {mode === 'docked' && selected !== null && (
                <section aria-labelledby="work-item-docked" className={`mt-4 ${sheet}`}>
                    <ShortInfo item={selected} headingId="work-item-docked" onClose={close} />
                </section>
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
