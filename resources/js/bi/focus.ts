import { uiRegistry } from '../ui/registry';

/**
 * Moves the keyboard focus to control `uiId` once the page shows it: renaming, deleting and moving a node take the
 * focused control away or turn it off, and a person with a keyboard would start again at the top of the page.
 */
export function focusNext(uiId: string): void {
    requestAnimationFrame(() => {
        const element = uiRegistry.actions.find(uiId)?.element;
        if (element instanceof HTMLElement) element.focus();
    });
}
