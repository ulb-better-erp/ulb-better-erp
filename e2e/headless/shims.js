// Host shims of the headless client (okf/ai-control/headless.md, e2e/driver/headless.ts): browser
// behaviour the web client relies on that happy-dom lacks. Page-side code, run before the client.
// Each shim names its reason; a new one goes here with its reason, never into the app.
(() => {
    const p = HTMLElement.prototype;
    // The Inertia progress bar is a popover; it only paints, so nothing is lost without it.
    if (!p.showPopover) {
        p.showPopover = function () {};
        p.hidePopover = function () {};
        p.togglePopover = function () {
            return false;
        };
    }
    // The frame clock. happy-dom runs animation frames before timers that are already due; a browser
    // paints at most every ~16 ms, so work the client defers by a short timer (the document title of a
    // new page) is done before the bridge's "two quiet frames" end, as in a browser.
    const FRAME_MS = 16;
    window.requestAnimationFrame = (callback) => setTimeout(() => callback(performance.now()), FRAME_MS);
    window.cancelAnimationFrame = (handle) => clearTimeout(handle);
    // Desktop notifications (the chat app, CHT-11.4): happy-dom has no Notification, a browser has one
    // that asks before it allows, so the app shows its button to allow them in both.
    if (typeof window.Notification === 'undefined') {
        window.Notification = class Notification {
            static permission = 'default';
            static requestPermission() {
                return Promise.resolve(Notification.permission);
            }
        };
    }
})();
