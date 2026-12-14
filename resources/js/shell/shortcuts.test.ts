import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it, vi } from 'vitest';

import { SHORTCUTS, listen, shortcutOf, type KeyPress } from './shortcuts';

/**
 * WCAG 2.1.4 "Character Key Shortcuts" (#285): a shortcut needs Ctrl or Cmd, and every shortcut is in
 * `shortcuts.ts`, so this test sees them all. A key listener on the window or document anywhere else
 * would be a shortcut this check cannot see; a widget's own `onKeyDown` (a combobox) is not a shortcut.
 */
const ROOT = join(__dirname, '..');
const GLOBAL_KEYS =
    /(window|document)\s*\.\s*addEventListener\(\s*['"]key(down|up|press)['"]|\bon(keydown|keyup|keypress)\s*=/;

function sources(dir: string): string[] {
    return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) return sources(path);
        return /\.tsx?$/.test(path) && !path.includes('.test.') ? [path] : [];
    });
}

const press = (key: string, more: Partial<KeyPress> = {}): KeyPress => ({
    key,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    ...more,
});

describe('keyboard shortcuts', () => {
    it('every shortcut needs Ctrl or Cmd and has a distinct key', () => {
        for (const shortcut of SHORTCUTS) expect(shortcut.mod, shortcut.id).toBe(true);
        const keys = SHORTCUTS.map((shortcut) => `${shortcut.key}:${shortcut.shift}`);
        expect(new Set(keys).size).toBe(keys.length);
    });

    it('a plain or Alt key press is no shortcut', () => {
        for (const shortcut of SHORTCUTS) {
            expect(shortcutOf(press(shortcut.key, { shiftKey: shortcut.shift }))).toBeNull();
            expect(
                shortcutOf(press(shortcut.key, { ctrlKey: true, altKey: true, shiftKey: shortcut.shift })),
            ).toBeNull();
        }
    });

    it('Ctrl or Cmd with the key opens the palette; with Shift and P only commands', () => {
        expect(shortcutOf(press('k', { ctrlKey: true }))).toBe('palette');
        expect(shortcutOf(press('K', { metaKey: true }))).toBe('palette');
        expect(shortcutOf(press('P', { ctrlKey: true, shiftKey: true }))).toBe('paletteCommands');
        expect(shortcutOf(press('p', { ctrlKey: true }))).toBeNull();
    });

    it('listens on the target and stops the browser default only for a shortcut', () => {
        let handler: ((event: KeyboardEvent) => void) | undefined;
        const target = {
            addEventListener: vi.fn((_: string, listener: (event: KeyboardEvent) => void) => (handler = listener)),
            removeEventListener: vi.fn(),
        };
        const run = vi.fn();
        const stop = listen(target as unknown as Window, run);
        const preventDefault = vi.fn();
        handler?.({ ...press('k', { ctrlKey: true }), preventDefault } as unknown as KeyboardEvent);
        handler?.({ ...press('a'), preventDefault } as unknown as KeyboardEvent);
        expect(run).toHaveBeenCalledExactlyOnceWith('palette');
        expect(preventDefault).toHaveBeenCalledTimes(1);
        stop();
        expect(target.removeEventListener).toHaveBeenCalledWith('keydown', handler);
    });

    it('finds a global key listener', () => {
        expect(GLOBAL_KEYS.test("window.addEventListener('keydown', go)")).toBe(true);
        expect(GLOBAL_KEYS.test('document.onkeydown = go')).toBe(true);
        expect(GLOBAL_KEYS.test('<Field onKeyDown={go} />')).toBe(false);
    });

    it('no key listener on the window or document outside shortcuts.ts', () => {
        const found = sources(ROOT)
            .filter((path) => !path.endsWith(join('shell', 'shortcuts.ts')))
            .filter((path) => GLOBAL_KEYS.test(readFileSync(path, 'utf8')))
            .map((path) => `resources/js/${relative(ROOT, path)}: register the shortcut in shell/shortcuts.ts`);
        expect(found).toEqual([]);
    });
});
