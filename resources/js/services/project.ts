// The project of a service draft and what its next decision point needs (SLC-09.5 to SLC-09.8). Pure helpers; the
// component is Project.tsx.

export interface Tally {
    done: number;
    total: number;
}

export interface Need {
    kind: 'field' | 'user_stories' | 'prototype';
    key: string;
    label: string;
    role: string;
    role_label: string;
}

export interface Project {
    project: { space_id: number; space: string; progress: Tally | null } | null;
    linked: boolean;
    may_link: boolean;
    may_unlink: boolean;
    choices: { id: number; name: string }[];
    next_point: number | null;
    needs: Need[];
    /** User stories and prototype are left out: the viewer does not see the linked space. */
    evidence_hidden: boolean;
}

/** The draft as the space page names it (SLC-09.6). */
export interface DraftNote {
    id: number;
    service_id: string;
    name: string;
    phase_label: string;
    segment_label: string;
}

export function projectPath(serviceId: number): string {
    return `/api/services/${serviceId}/project`;
}

/** The share of done work items in whole percent; `null` without any. */
export function percent(tally: Tally): number | null {
    return tally.total === 0 ? null : Math.round((tally.done / tally.total) * 100);
}

/** The draft from the space page's `notes` prop, or `null`. */
export function draftNote(notes: Record<string, unknown> | undefined): DraftNote | null {
    const note = notes?.service_draft;
    if (typeof note !== 'object' || note === null) return null;
    const { id, name } = note as Partial<DraftNote>;
    return typeof id === 'number' && typeof name === 'string' ? (note as DraftNote) : null;
}
