// The chat app is the platform's chat alone (CHT-11.2): it lives under one path of the platform's origin.
// Anything outside that path belongs to the full platform and opens in the browser, not in the app window.

/** The start address and the scope of the app's manifest (public/chat-app/manifest.webmanifest). */
export const APP_PATH = '/chat-app';

/** Whether an address belongs to the chat app: the same origin and under its path. */
export function inChatApp(target: string | URL, origin: string): boolean {
    let url: URL;
    try {
        url = new URL(target, origin);
    } catch {
        return false;
    }
    return url.origin === origin && (url.pathname === APP_PATH || url.pathname.startsWith(`${APP_PATH}/`));
}
