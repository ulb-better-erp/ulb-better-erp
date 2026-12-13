// Approvals of a document (bundle approvals, #44/#45): the types of `approvals.show` and the texts of the
// panel beside the document. The server decides who may approve; the panel only shows its answer.

import { command } from '../http/command';
import { t } from '../i18n';

export type Part = 'do' | 'approve' | 'consult' | 'inform';
export type HolderState = 'approved' | 'done' | 'open' | 'wrote' | 'involved';

export interface Person {
    id: number;
    name: string | null;
}

export interface RuleState {
    rule_id: number;
    role: string | null;
    artifact_type: string | null;
    space_id: number | null;
    part: Part;
    letter: string;
    approval: { approver: Person | null; at: string } | null;
    holders: { person: Person; state: HolderState }[];
    unnamed: number;
}

export interface Status {
    approvable: boolean;
    approved: boolean;
    may_approve: boolean;
    method: 'raci' | 'daci';
    rules: RuleState[];
}

export function statusPath(artifact: string): string {
    return `/api/approvals/${encodeURIComponent(artifact)}`;
}

/** The approvals of `artifact`, or `null` when the caller may not see them (bundle off, no such type). */
export async function load(artifact: string): Promise<Status | null> {
    try {
        return (await command('GET', statusPath(artifact))) as Status;
    } catch {
        return null;
    }
}

/** The name of a part in the document's method, such as "Rechenschaftspflichtig" (RACI's A). */
export function partLabel(method: Status['method'], part: Part): string {
    return t(`approvals.part.${method}.${part}`);
}

/** The state of a holder in German. */
export function stateLabel(state: HolderState): string {
    return t(`approvals.state.${state}`);
}

/** A person's name, or a neutral word when the viewer may not see them or the account is gone. */
export function personName(person: Person | null): string {
    if (person === null) return t('approvals.somePerson');
    return person.name ?? t('approvals.unknownUser');
}

/** The role of a rule, or a neutral word when the viewer does not see its owner. */
export function roleName(rule: RuleState): string {
    return rule.role ?? t('approvals.hiddenRole');
}

/** The holders not named, in German: "eine weitere Person" or "3 weitere Personen". */
export function unnamedLabel(count: number): string {
    return count === 1 ? t('approvals.unnamedOne') : t('approvals.unnamed', { count: String(count) });
}
