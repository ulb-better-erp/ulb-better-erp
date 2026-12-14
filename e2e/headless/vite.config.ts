import { fileURLToPath } from 'node:url';

import inertia from '@inertiajs/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite-plus';

// The headless client (okf/ai-control/headless.md): the web client with the UI bridge as one classic
// script, for the browser-free host. Built only for tests; never served by the app, never shipped.
const root = fileURLToPath(new URL('../..', import.meta.url));

export default defineConfig({
    root,
    configFile: false,
    publicDir: false,
    // The same React build as the shipped client; the bridge as in the e2e build (VITE_TEST_ENV=1).
    define: {
        'import.meta.env.VITE_TEST_ENV': JSON.stringify('1'),
        'process.env.NODE_ENV': JSON.stringify('production'),
    },
    plugins: [inertia(), react()],
    build: {
        outDir: fileURLToPath(new URL('../.headless', import.meta.url)),
        emptyOutDir: true,
        minify: false,
        cssCodeSplit: false,
        lib: {
            entry: 'resources/js/app.tsx',
            formats: ['iife'],
            name: 'ulbHeadless',
            fileName: () => 'client.js',
            cssFileName: 'client',
        },
    },
});
