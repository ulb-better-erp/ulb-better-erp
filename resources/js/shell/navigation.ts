import type { TextKey } from '../i18n';
import type { IconName } from '../ui/Icon';
import { uiKey } from '../ui/registry';

export interface NavigationEntry {
    href: string;
    label: TextKey;
    /** Shown before the text (DS-ICO-01). */
    icon: IconName;
}

// The search field sits above these entries and "Mir zugewiesen" comes first (UX-03).
// Bundles add their entries on the server (`NavEntry`, shared prop `navigation`, see `bundleEntriesOf`).
export const navigation: readonly NavigationEntry[] = [
    { href: '/assigned', label: 'shell.assigned', icon: 'user' },
    { href: '/', label: 'shell.home', icon: 'home' },
];

/** The UI ID of a navigation link to `href`: any path, `/okr/roadmap` too, gives a valid ID (ui-bridge.md). */
export function navId(href: string): string {
    return `shell.nav:${uiKey(href.slice(1))}`;
}

/**
 * The one entry `path` is in: the entry with the same path, else the longest one it lies below. So `/okr/roadmap`
 * marks only its own entry, never also `/okr` (one `aria-current` per navigation).
 */
export function currentHref(path: string, hrefs: readonly string[]): string | undefined {
    let best: string | undefined;
    for (const href of hrefs) {
        const inside = path === href || (href !== '/' && path.startsWith(`${href}/`));
        if (inside && (best === undefined || href.length > best.length)) best = href;
    }
    return best;
}
