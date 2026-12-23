// Service ideas from anyone in the library (SLC-09.3, SLC-09.4): the portal's section, filled by the service
// catalog. Pure helpers; the component is ServiceIdeas.tsx.

/** An open idea intake: the name its opener gave it, never the unit's own name. */
export interface Intake {
    owner_unit_id: number;
    name: string;
}

/** An idea as its submitter sees it: never the whole draft. */
export interface Idea {
    id: number;
    service_id: string;
    name: string;
    short_description: string;
    phase_label: string;
    segment_label: string;
}

/** A readable service with a similar name (SLC-09.4). */
export interface Similar {
    id: number;
    service_id: string;
    name: string;
}

/** The portal section `service_ideas`. */
export interface IdeaSection {
    intakes: Intake[];
    ideas: Idea[];
}

/** What submitting answers. */
export interface Submitted {
    idea: Idea;
    similar: Similar[];
}

export const IDEAS_PATH = '/api/service-ideas';

/** The section from the portal's `sections` prop, or `null` while the service catalog is off. */
export function ideaSection(sections: Record<string, unknown> | undefined): IdeaSection | null {
    const section = sections?.service_ideas;
    if (typeof section !== 'object' || section === null) return null;
    const { intakes, ideas } = section as Partial<IdeaSection>;
    return Array.isArray(intakes) && Array.isArray(ideas) ? { intakes, ideas } : null;
}

/** The ideas after `submitted`: newest first, without a second copy. */
export function withIdea(ideas: Idea[], submitted: Idea): Idea[] {
    return [submitted, ...ideas.filter((idea) => idea.id !== submitted.id)];
}
