// The service worker of the chat app (CHT-11.1): it caches the app's code only (public/chat-app/sw.js).
import { APP_PATH } from './scope';

export const WORKER_URL = `${APP_PATH}/sw.js`;

/** Registers the worker with the app's scope; where the browser has none, the app still works online. */
export function registerWorker(navigatorLike: Pick<Navigator, 'serviceWorker'> | { serviceWorker?: undefined }): void {
    const container = navigatorLike.serviceWorker;
    if (container === undefined) return;
    void container.register(WORKER_URL, { scope: `${APP_PATH}/` }).catch(() => undefined);
}
