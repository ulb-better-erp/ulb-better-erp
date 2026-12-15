/**
 * The keyboard shortcuts of the web client, all in this one list (#285, WCAG 2.1.4 "Character Key
 * Shortcuts"). Every shortcut needs Ctrl or Cmd, so typing in a field or speech input never triggers one;
 * `shortcuts.test.ts` refuses a shortcut without a modifier and a key listener anywhere but here.
 */

export type ShortcutId = 'palette' | 'paletteCommands';

export interface Shortcut {
    id: ShortcutId;
    /** `KeyboardEvent.key`, lower case. */
    key: string;
    /** Ctrl on Windows and Linux, Cmd on macOS; always required. */
    mod: true;
    shift: boolean;
    /** As `aria-keyshortcuts` writes it, Windows and Linux form first. */
    aria: string;
}

export const SHORTCUTS: readonly Shortcut[] = [
    // Ctrl+K as GitHub, Slack and Linear; Ctrl+Shift+P as VS Code's command list. Not Ctrl+P: that prints.
    { id: 'palette', key: 'k', mod: true, shift: false, aria: 'Control+K Meta+K' },
    { id: 'paletteCommands', key: 'p', mod: true, shift: true, aria: 'Control+Shift+P Meta+Shift+P' },
];

export interface KeyPress {
    key: string;
    ctrlKey: boolean;
    metaKey: boolean;
    shiftKey: boolean;
    altKey: boolean;
}

/** The shortcut a key press means, or `null`. */
export function shortcutOf(event: KeyPress): ShortcutId | null {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return null;
    const key = event.key.toLowerCase();
    return SHORTCUTS.find((shortcut) => shortcut.key === key && shortcut.shift === event.shiftKey)?.id ?? null;
}

/** Listens for the shortcuts on `target` (the window); returns the function that stops listening. */
export function listen(
    target: Pick<Window, 'addEventListener' | 'removeEventListener'>,
    run: (id: ShortcutId) => void,
) {
    const onKey = (event: KeyboardEvent) => {
        const id = shortcutOf(event);
        if (id === null) return;
        event.preventDefault();
        run(id);
    };
    target.addEventListener('keydown', onKey);
    return () => target.removeEventListener('keydown', onKey);
}
