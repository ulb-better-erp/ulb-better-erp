// Service worker of the chat app (CHT-11, okf/requirements/cht/CHT-11.md): it caches the app's CODE only,
// the built, content-hashed files under /build/assets/ and the offline page. Messages, the page itself
// (it carries the person's data), /api and everything else are never cached: on a shared desktop nothing
// of a conversation stays behind (class V2 data). Offline, a page load shows the offline page.
const CACHE = 'chat-app-code-v1';
const OFFLINE = '/chat-app/offline.html';
const CODE = '/build/assets/';

/** Whether a request is the app's code: a GET of a built file on the own origin. */
function isCode(request, origin) {
    const url = new URL(request.url);
    return request.method === 'GET' && url.origin === origin && url.pathname.startsWith(CODE);
}

self.addEventListener('install', (event) => {
    event.waitUntil(caches.open(CACHE).then((cache) => cache.add(OFFLINE)));
    self.skipWaiting();
});

self.addEventListener('activate', (event) => {
    event.waitUntil(
        caches
            .keys()
            .then((names) => Promise.all(names.filter((name) => name !== CACHE).map((name) => caches.delete(name))))
            .then(() => self.clients.claim()),
    );
});

self.addEventListener('fetch', (event) => {
    const { request } = event;
    if (request.mode === 'navigate') {
        event.respondWith(fetch(request).catch(() => caches.match(OFFLINE)));
        return;
    }
    if (!isCode(request, self.location.origin)) return;
    event.respondWith(
        caches.open(CACHE).then((cache) =>
            cache.match(request).then(
                (hit) =>
                    hit ||
                    fetch(request).then((response) => {
                        if (response.ok) cache.put(request, response.clone());
                        return response;
                    }),
            ),
        ),
    );
});
