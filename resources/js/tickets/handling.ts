// The service team's handling of a ticket (#50): status, deadline, notes, text blocks; paths of the same
// commands MCP offers, and the conversions the pages need.

export const STATUSES = ['new', 'open', 'waiting', 'resolved', 'closed'] as const;

export type Status = (typeof STATUSES)[number];

/** Whether `value` is a known status. */
export function isStatus(value: string): value is Status {
    return (STATUSES as readonly string[]).includes(value);
}

export function statusPath(ticketId: number): string {
    return `/api/tickets/${ticketId}/status`;
}

export function deadlinePath(ticketId: number): string {
    return `/api/tickets/${ticketId}/deadline`;
}

/** Where the team sets a ticket's category (issue 47). */
export function categoryPath(ticketId: number): string {
    return `/api/tickets/${ticketId}/category`;
}

export function notePath(ticketId: number): string {
    return `/api/tickets/${ticketId}/notes`;
}

export function renderPath(ticketId: number, blockId: number): string {
    return `/api/tickets/${ticketId}/text-blocks/${blockId}`;
}

export function blocksPath(spaceId: number, blockId?: number): string {
    const base = `/api/spaces/${spaceId}/ticket-text-blocks`;
    return blockId === undefined ? base : `${base}/${blockId}`;
}

function two(n: number): string {
    return n.toString().padStart(2, '0');
}

/** An RFC 3339 time as `TT.MM.JJJJ HH:MM` in the browser's time zone; empty when missing or invalid. */
export function toLocalInput(at: string | null | undefined): string {
    if (!at) return '';
    const date = new Date(at);
    if (Number.isNaN(date.getTime())) return '';
    return `${two(date.getDate())}.${two(date.getMonth() + 1)}.${date.getFullYear()} ${two(date.getHours())}:${two(date.getMinutes())}`;
}

/**
 * `TT.MM.JJJJ HH:MM` (time optional, then 00:00) in the browser's time zone as RFC 3339 in UTC; null when
 * empty, `undefined` when it is no valid date. A plain text field, one Tab stop, instead of a segmented
 * `datetime-local` field.
 */
export function fromLocalInput(value: string): string | null | undefined {
    const text = value.trim();
    if (text === '') return null;
    const match = /^(\d{1,2})\.(\d{1,2})\.(\d{4})(?:,?\s+(\d{1,2}):(\d{2}))?$/.exec(text);
    if (!match) return undefined;
    const [day, month, year, hour, minute] = match.slice(1).map((part) => (part === undefined ? 0 : Number(part)));
    const date = new Date(year!, month! - 1, day!, hour!, minute!);
    const same =
        date.getFullYear() === year &&
        date.getMonth() === month! - 1 &&
        date.getDate() === day &&
        date.getHours() === hour &&
        date.getMinutes() === minute;
    return same ? date.toISOString().replace('.000Z', 'Z') : undefined;
}

/** Inserts `text` into `current`: appended after a blank line, or alone when empty. */
export function insertText(current: string, text: string): string {
    return current.trim() === '' ? text : `${current.replace(/\s+$/, '')}\n\n${text}`;
}
