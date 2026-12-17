// Requirements (issue 72, ANF-01, ANF-07): the shapes the server sends and the pure helpers of the page.
// Markers are numbers per mille of the image; the client draws them as SVG, never from markup.

export type Shape = 'arrow' | 'circle' | 'rect';

export interface Point {
    x: number;
    y: number;
}

export interface Marker {
    shape: Shape;
    from: Point;
    to: Point;
    label: string;
}

export interface Image {
    file_id: number;
    alt: string;
    markers: Marker[];
}

export interface Section {
    key: string;
    heading: string;
    text: string;
    images: Image[];
}

export interface Changes {
    added: string[];
    changed: string[];
    removed: string[];
}

export interface VersionEntry {
    number: number;
    title: string;
    created_at: string;
    released: boolean;
    changes: Changes;
}

export interface SpaceRef {
    id: number;
    name: string;
}

export interface Detail {
    id: number;
    ref: string;
    space: SpaceRef;
    current_version: number;
    released_version: number | null;
    release_note: string | null;
    version: { number: number; title: string; sections: Section[]; created_at: string };
    versions: VersionEntry[];
    state: string | null;
    /** The intake it came through, when submitted from outside the team (issue 74). */
    submitted: { intake: string; mine: boolean } | null;
    /** Whether the viewer sees the space; else only its own submission, without workflow and approvals. */
    sees_space: boolean;
    may_write: boolean;
}

/** A space's door for submissions from outside its team (issue 74, ANF-11). */
export interface Intake {
    id: number;
    name: string;
    open: boolean;
}

/** A space the viewer manages, with its intake. */
export interface ManagedSpace extends SpaceRef {
    intake: Intake | null;
}

export interface Summary {
    id: number;
    ref: string;
    title: string;
    space: SpaceRef;
    current_version: number;
    released_version: number | null;
    updated_at: string;
    url: string;
}

export interface Limits {
    title: number;
    sections: number;
    heading: number;
    text: number;
    images: number;
    markers: number;
    label: number;
    scale: number;
    intake_name: number;
}

export const SHAPES: Shape[] = ['arrow', 'circle', 'rect'];

/** The REST path of a requirement. */
export function requirementPath(id: number): string {
    return `/api/requirements/${id}`;
}

/** A link to a Penpot design (issue 79, ANF-10). */
export interface PenpotLink {
    id: number;
    url: string;
    title: string;
    /** The preview image's download; `null` without one or for a reader outside the space. */
    preview_url: string | null;
}

/** The Penpot links of a requirement. */
export interface PenpotLinks {
    links: PenpotLink[];
    may_write: boolean;
    /** The Penpot host new links must point to. */
    host: string;
}

/** The REST path of a requirement's Penpot links. */
export function penpotLinksPath(requirementId: number): string {
    return `/api/requirements/${requirementId}/penpot-links`;
}

/** The REST path that submits a requirement through an intake. */
export function submitPath(intakeId: number | string): string {
    return `/api/requirement-intakes/${intakeId}/requirements`;
}

/** The REST path of a space's intake. */
export function intakePath(spaceId: number): string {
    return `/api/spaces/${spaceId}/requirements/intake`;
}

/** The download of a file of a space, which the image shows. */
export function imageUrl(spaceId: number, fileId: number): string {
    return `/files/spaces/${spaceId}/${fileId}`;
}

/** The key after the last section: `3` after `2.1`, `1` for none. */
export function nextKey(sections: Section[]): string {
    const last = sections.at(-1);
    if (last === undefined) return '1';
    const top = Number.parseInt(last.key.split('.')[0] ?? '0', 10);
    return String(Number.isNaN(top) ? sections.length + 1 : top + 1);
}

/** What a version changed, as one short German line's parts; empty when nothing. */
export function changedKeys(changes: Changes): { added: string; changed: string; removed: string } {
    return {
        added: changes.added.join(', '),
        changed: changes.changed.join(', '),
        removed: changes.removed.join(', '),
    };
}
