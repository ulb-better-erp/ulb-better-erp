import type { TextKey } from '../i18n';
import type { IconName } from '../ui/Icon';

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
