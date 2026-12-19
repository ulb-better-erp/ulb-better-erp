// Desktop notifications of the chat app (CHT-11.4): while the app runs and the person allowed it, a new
// unread mention raises one. Nothing is asked on start; the person chooses to allow them.
import type { Mention } from '../shell/chatMentions';

/** The unread mentions not seen before; the first load only remembers, so opening the app is quiet. */
export function fresh(known: Set<number> | null, mentions: Mention[]): Mention[] {
    if (known === null) return [];
    return mentions.filter((mention) => !mention.read && !known.has(mention.id));
}

/** The ids of all mentions, as the next `known`. */
export function remember(mentions: Mention[]): Set<number> {
    return new Set(mentions.map((mention) => mention.id));
}

export type Permission = 'granted' | 'denied' | 'default' | 'unsupported';

export function permissionOf(api: { permission: NotificationPermission } | undefined): Permission {
    return api === undefined ? 'unsupported' : api.permission;
}
