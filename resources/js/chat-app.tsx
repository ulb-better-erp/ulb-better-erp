// Own entry of the chat app (CHT-11, own size budget `chat_app_entry_js_gzip_bytes`): it loads only the
// pages of resources/js/pages/chat-app/, so the app never carries the platform's pages.
import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import type { ComponentType } from 'react';

import { inChatApp } from './chatApp/scope';
import { registerWorker } from './chatApp/register';
import { applyTheme, storedTheme } from './shell/theme';
import { installBridge } from './ui/bridge';
import { uiRegistry } from './ui/registry';

applyTheme(document.documentElement, storedTheme(window.localStorage));

if (import.meta.env.VITE_TEST_ENV === '1') installBridge(window, router, uiRegistry);

// A link out of the app (an artifact of the platform) opens in the browser, never inside the app window.
router.on('before', (event) => {
    const target = event.detail.visit.url;
    if (inChatApp(target, window.location.origin)) return;
    event.preventDefault();
    window.open(target.toString(), '_blank', 'noopener');
});

registerWorker(navigator);

const pages = import.meta.glob<{ default: ComponentType }>('./pages/chat-app/*.tsx');

void createInertiaApp({
    serverHead: true,
    progress: { includeCSS: false },
    resolve: async (name) => {
        const load = pages[`./pages/${name}.tsx`];
        if (load === undefined) throw new Error(`The chat app has no page ${name}`);
        return (await load()).default;
    },
});
