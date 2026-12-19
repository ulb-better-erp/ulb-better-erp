import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// Fresh accounts for driver actors and scenario runs, created through the application's own
// `user:create` command (as the e2e setup does). The password never leaves this module's
// caller; MCP results never carry it (okf/ai-control/driver-tools.md, "Not offered").

export interface Account {
    email: string;
    password: string;
}

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');

/**
 * `administrator` makes the account the root administrator (`roles:bootstrap`, role "Administration"):
 * the persona org-admin. It needs the organisation's root unit (the seeder `organisation`).
 */
export function createAccount(prefix = 'actor', administrator = false): Account {
    const account = {
        email: `${prefix}-${randomBytes(6).toString('hex')}@example.test`,
        password: randomBytes(18).toString('hex'),
    };
    const dir = mkdtempSync(join(tmpdir(), 'ulb-account-'));
    const passwordFile = join(dir, 'password');
    writeFileSync(passwordFile, account.password, { mode: 0o600 });
    try {
        const bin = process.env.ULB_BIN ?? join(root, 'target/debug/ulb-better-erp');
        execFileSync(bin, ['user:create', account.email, 'E2E', '--kind', 'staff', '--password-file', passwordFile], {
            cwd: root,
            stdio: 'pipe',
        });
        if (administrator) execFileSync(bin, ['roles:bootstrap', account.email], { cwd: root, stdio: 'pipe' });
    } finally {
        rmSync(dir, { recursive: true, force: true });
    }
    return account;
}
