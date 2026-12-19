import { defineConfig, devices, type ReporterDescription } from '@playwright/test';

// The app is started by the CI job (or by hand: `cargo run` at the root)
// before the tests run; BASE_URL points at it.
const executablePath = process.env.PW_CHROMIUM_PATH;
export const signedIn = '.auth/signed-in.json';

const base: ReporterDescription[] = process.env.CI ? [['github'], ['html', { open: 'never' }]] : [['list']];
const json: ReporterDescription[] = [['json']];

export default defineConfig({
    testDir: './tests',
    forbidOnly: !!process.env.CI,
    retries: 0,
    timeout: 30_000,
    // The whole run: 5 minutes was reached at 345 tests (PR 384, 2026-12-14), and every new page
    // adds 8 walk tests. 10 minutes was reached at 529 tests (2026-12-19: main's run ended at "10.0m" and
    // the next page's tests ran into it); the job's own limit is 30. A hanging test still fails after
    // `timeout` alone.
    globalTimeout: 15 * 60_000,
    // PLAYWRIGHT_JSON_OUTPUT_FILE (set by the CI runs) adds the JSON report that
    // `cargo xtask requirement-results` reads: only a green test proves its criterion.
    reporter: [...base, ...(process.env.PLAYWRIGHT_JSON_OUTPUT_FILE ? json : [])],
    use: {
        baseURL: process.env.BASE_URL ?? 'http://127.0.0.1:8000',
        trace: 'off',
        launchOptions: executablePath ? { executablePath } : {},
    },
    // The pages need a signed-in account (issue #8): `setup` signs in once
    // with the e2e account and every project starts with that session.
    // The V3 build (`ZONE=v3`, V3 steps of the CI job "E2E (Playwright)", #122) runs only `*.v3.ts`:
    // its pages need the second factor, which the N specs do not pass.
    projects:
        process.env.ZONE === 'v3'
            ? [{ name: 'v3', testMatch: /.*\.v3\.ts/, use: { ...devices['Desktop Chrome'] } }]
            : [
                  { name: 'setup', testMatch: /.*\.setup\.ts/ },
                  {
                      name: 'desktop',
                      dependencies: ['setup'],
                      use: { ...devices['Desktop Chrome'], storageState: signedIn },
                  },
                  {
                      name: 'phone',
                      dependencies: ['setup'],
                      use: { ...devices['Pixel 7'], storageState: signedIn },
                  },
              ],
});
