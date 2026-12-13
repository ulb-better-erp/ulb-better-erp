import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

// The CI job "E2E (Playwright)" runs the e2e suite and then its own steps (the load test) against one
// database. A team that a workflow step names with `--team` is that step's fixture: it creates the team's
// space and its accounts. An e2e file that names the same team can take that fixture first and break the
// step (#52: the e2e suite created the space of Team 1.1.2, then `space:create Lasttest` failed with "the
// team has a space already"). An e2e file that creates spaces names none of these teams; reading or
// linking a team elsewhere is fine. Demo data (demo:seed, core-spaces) gives every demo team a space, so the
// load step creates its space with `--keep`.

/** The CLI commands that create a team's fixture once. */
const CREATING = ['space:create'];

const REPO = join(__dirname, '..', '..', '..');

function files(dir: string, pattern: RegExp): string[] {
    return readdirSync(dir)
        .filter((name) => pattern.test(name))
        .map((name) => join(dir, name));
}

/** The teams the workflows name with `--team "<team>"` or `--team <team>`. */
export function workflowTeams(text: string): string[] {
    return [...text.matchAll(/--team\s+(?:"([^"]+)"|'([^']+)'|(\S+))/g)].map((m) => m[1] ?? m[2] ?? m[3]!);
}

/** Whether `text` names `team` as a whole string literal. */
export function namesTeam(text: string, team: string): boolean {
    return [`'${team}'`, `"${team}"`, `\`${team}\``].some((literal) => text.includes(literal));
}

describe('fixtures shared by the e2e suite and the CI steps', () => {
    it('finds the teams of workflow steps', () => {
        expect(workflowTeams('a --team "Team 1.1.2" b --team X --team \'Y Z\'')).toEqual(['Team 1.1.2', 'X', 'Y Z']);
        expect(namesTeam("['Raum', 'Team 1.1.2']", 'Team 1.1.2')).toBe(true);
        expect(namesTeam("'Team 1.1.20'", 'Team 1.1.2')).toBe(false);
    });

    it('no e2e file creates a fixture of a team that a workflow step uses', () => {
        const workflows = files(join(REPO, '.github', 'workflows'), /\.ya?ml$/);
        const reserved = [...new Set(workflows.flatMap((path) => workflowTeams(readFileSync(path, 'utf8'))))];
        expect(reserved.length).toBeGreaterThan(0);
        const clashes = files(join(REPO, 'e2e', 'tests'), /\.ts$/).flatMap((path) => {
            const text = readFileSync(path, 'utf8');
            if (!CREATING.some((name) => text.includes(`'${name}'`))) return [];
            return reserved.filter((team) => namesTeam(text, team)).map((team) => `${path}: ${team}`);
        });
        expect(clashes).toEqual([]);
    });
});
