import { readStored, type Store, writeStored } from '../shell/storage';

/**
 * How a click on a work item's card shows its details (WI-11): the short info as a dialog, docked at
 * the bottom of the page, or straight the full page. The choice is remembered in the browser, like the
 * theme and the chat column.
 */
export type DetailMode = 'quick' | 'docked' | 'full';

/** Every mode, in the order the switch shows them. */
export const DETAIL_MODES: readonly DetailMode[] = ['quick', 'docked', 'full'];

export const DETAIL_MODE_KEY = 'ulb.workItems.detailMode';

/** The remembered mode; the short info as a dialog when none is remembered or the value is unknown. */
export function detailModeOf(store: Store | undefined): DetailMode {
    const stored = readStored(store, DETAIL_MODE_KEY);
    return DETAIL_MODES.find((mode) => mode === stored) ?? 'quick';
}

export function storeDetailMode(store: Store | undefined, mode: DetailMode): void {
    writeStored(store, DETAIL_MODE_KEY, mode);
}

/** The full page of work item `number` ("Groß öffnen"). */
export function fullPagePath(number: number): string {
    return `/work-items/${number}`;
}

/** The base64 content of a `data:` URL as `FileReader.readAsDataURL` gives it (the part after the comma). */
export function base64OfDataUrl(url: string): string {
    const comma = url.indexOf(',');
    return comma < 0 ? '' : url.slice(comma + 1);
}
