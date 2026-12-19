import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
        overrides: [
            {
                // One session per worker: specs take `test` from fixtures.ts (okf/ops/testing.md).
                files: ['e2e/tests/**/*.spec.ts'],
                rules: {
                    'no-restricted-imports': [
                        'error',
                        {
                            paths: [
                                {
                                    name: '@playwright/test',
                                    importNames: ['test'],
                                    message: "Import `test` from './fixtures': one session per worker.",
                                },
                            ],
                        },
                    ],
                },
            },
        ],
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**'],
    },
    plugins: lazyPlugins(() => [
        // Unit tests need no Laravel integration; its plugin refuses to start in CI outside a build.
        process.env.VITEST
            ? []
            : laravel({
                  input: ['resources/js/app.tsx', 'resources/js/chat-app.tsx'],
                  refresh: ['resources/views/**'],
                  // The Rust server uses HTTP by default.
                  detectTls: false,
              }),
        inertia(),
        react(),
        tailwindcss(),
    ]),
    test: {
        include: ['resources/js/**/*.test.{ts,tsx}'],
    },
    server: {
        host: 'localhost',
        // The app writes to storage/ and Cargo to target/: neither is a change to the frontend.
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
