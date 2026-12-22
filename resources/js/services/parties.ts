// The persons of a service draft (SLC-09.1, SLC-09.2): product owner, project lead and the expert group of each
// decision point. Pure helpers; the component is Parties.tsx.

/** A role as the form names it: `expert-2` is an expert of decision point 2. */
export type RoleChoice = 'product_owner' | 'project_lead' | 'expert-1' | 'expert-2' | 'expert-3' | 'expert-4';

/** A role as the list shows it: a stakeholder submitted the idea (SLC-09.3) and is never named in the form. */
export type ShownRole = RoleChoice | 'stakeholder';

export const ROLE_CHOICES: RoleChoice[] = [
    'product_owner',
    'project_lead',
    'expert-1',
    'expert-2',
    'expert-3',
    'expert-4',
];

export interface Party {
    user_id: number;
    name: string;
    role: 'product_owner' | 'project_lead' | 'expert' | 'stakeholder';
    point: number | null;
    label: string;
}

export interface Parties {
    parties: Party[];
    may_edit: boolean;
    choices: { id: number; name: string }[];
}

export interface Naming {
    product_owner: number | null;
    project_lead: number | null;
    experts: { point: number; accounts: number[] }[];
}

export function partiesPath(serviceId: number): string {
    return `/api/services/${serviceId}/parties`;
}

/** The form's name for the role of `party`. */
export function choiceOf(party: Pick<Party, 'role' | 'point'>): ShownRole {
    return party.role === 'expert' ? (`expert-${party.point ?? 1}` as RoleChoice) : party.role;
}

/** The parties with `user_id` named as `choice`: product owner and project lead are one each, so a new one replaces
 * the old. */
export function withParty(parties: Party[], user_id: number, choice: RoleChoice): Party[] {
    const single = choice === 'product_owner' || choice === 'project_lead';
    const kept = parties.filter((party) => !(choiceOf(party) === choice && (single || party.user_id === user_id)));
    const [role, point] = choice.startsWith('expert-')
        ? (['expert', Number(choice.slice('expert-'.length))] as const)
        : ([choice as 'product_owner' | 'project_lead', null] as const);
    return [...kept, { user_id, name: '', role, point, label: '' }];
}

/** The parties without `gone`. */
export function withoutParty(parties: Party[], gone: Party): Party[] {
    return parties.filter((party) => !(party.user_id === gone.user_id && choiceOf(party) === choiceOf(gone)));
}

/** Whether an editor may take `party` away: the product owner is replaced, a stakeholder stays. */
export function removable(party: Pick<Party, 'role'>): boolean {
    return party.role !== 'product_owner' && party.role !== 'stakeholder';
}

/** What the server takes from `parties`. */
export function namingOf(parties: Party[]): Naming {
    const one = (role: Party['role']) => parties.find((party) => party.role === role)?.user_id ?? null;
    const points = [...new Set(parties.filter((party) => party.role === 'expert').map((party) => party.point ?? 1))];
    return {
        product_owner: one('product_owner'),
        project_lead: one('project_lead'),
        experts: points
            .sort((a, b) => a - b)
            .map((point) => ({
                point,
                accounts: parties
                    .filter((party) => party.role === 'expert' && party.point === point)
                    .map((party) => party.user_id),
            })),
    };
}
