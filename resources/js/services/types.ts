// The service catalog (issue 92, SVC-02, SVC-06): the field table of the core data set 2.4 and the register.

export type FieldType = 'auto' | 'text' | 'long_text' | 'closed_list' | 'open_list';

export interface DataSetField {
    element: string;
    section: string;
    key: string;
    label: string;
    type: FieldType;
    help: string;
    mandatory_from?: number;
    default?: unknown;
    internal?: boolean;
    options?: string[];
    multiple?: boolean;
    max_length?: number | null;
}

export interface DataSet {
    name: string;
    version: string;
    fields: DataSetField[];
}

export type Phase = 'idea' | 'concretise' | 'design' | 'implement' | 'operate';

/** The phases in order (issue 91, SVC-01); the decision point after phase n is n. */
export const PHASES: Phase[] = ['idea', 'concretise', 'design', 'implement', 'operate'];

/** The handbook's three groups of the phases (SLC-09.13). */
export type Segment = 'creation' | 'engineering' | 'management';

/** The group of each phase: Service Creation (1), Service Engineering (2, 3), Service Management (4, 5). */
export const SEGMENT_OF: Record<Phase, Segment> = {
    idea: 'creation',
    concretise: 'engineering',
    design: 'engineering',
    implement: 'management',
    operate: 'management',
};

/** The sub-column of a draft in its phase (SVC-03): "bereit" raises the decision point. */
export type Step = 'working' | 'ready';

export interface Summary {
    id: number;
    service_id: string;
    name: string;
    short_description: string;
    phase: Phase;
    phase_label: string;
    step: Step;
    step_label: string;
    status: string;
    visibility: string;
    owner_unit_id: number;
    owner_unit: string;
}

export interface Gap {
    element: string;
    key: string;
    label: string;
}

export interface Detail extends Summary {
    /** The handbook's group of the phase (SLC-09.13). */
    segment: Segment;
    segment_label: string;
    record: Record<string, unknown>;
    next_point: number | null;
    missing: Gap[];
    may_edit: boolean;
    may_see_health: boolean;
}

/** One health metric of a service (issue 93, SVC-11). */
export interface Indicator {
    key: string;
    label: string;
    value: number;
    unit: string;
    target: number | null;
    direction: 'higher' | 'lower';
    rating: 'on_target' | 'off_target' | 'unrated';
    rating_label: string;
}

export interface Health {
    service: number;
    indicators: Indicator[];
    recorded_at: number | null;
}

/** What a form field holds: text, or for a list its entries (typed lists hold the text until they are sent). */
export type FormValue = string | string[];

export function servicePath(id: number): string {
    return `/services/${id}`;
}

export function apiPath(id?: number): string {
    return id === undefined ? '/api/services' : `/api/services/${id}`;
}

/** Whether the field is a list in the form. */
export function isList(field: DataSetField): boolean {
    return field.type === 'open_list' || (field.type === 'closed_list' && field.multiple === true);
}

/** The form's value of a stored one. */
export function formValue(field: DataSetField, value: unknown): FormValue {
    if (isList(field))
        return Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [];
    return typeof value === 'string' ? value : '';
}

/** An open list typed as text: one entry per comma or line, trimmed, empty ones dropped. */
export function entriesOf(text: string): string[] {
    return text
        .split(/[,\n]/)
        .map((entry) => entry.trim())
        .filter((entry) => entry !== '');
}

/** The values a form sends: every field a person fills, an empty one as null so it is cleared. */
export function valuesOf(fields: DataSetField[], form: Record<string, FormValue>): Record<string, unknown> {
    const values: Record<string, unknown> = {};
    for (const field of fields) {
        if (field.type === 'auto') continue;
        const raw = form[field.key] ?? (isList(field) ? [] : '');
        const value = isList(field) && typeof raw === 'string' ? entriesOf(raw) : raw;
        const empty = Array.isArray(value) ? value.length === 0 : value.trim() === '';
        values[field.key] = empty ? null : value;
    }
    return values;
}

/** A stored value as the page shows it; null when empty. */
export function shown(value: unknown): string | null {
    if (Array.isArray(value)) return value.length === 0 ? null : value.join(', ');
    if (typeof value === 'string') return value.trim() === '' ? null : value;
    return null;
}

/** The fields grouped by the data set's sections, in the table's order. */
export function sections(fields: DataSetField[]): { section: string; fields: DataSetField[] }[] {
    const out: { section: string; fields: DataSetField[] }[] = [];
    for (const field of fields) {
        const last = out[out.length - 1];
        if (last !== undefined && last.section === field.section) last.fields.push(field);
        else out.push({ section: field.section, fields: [field] });
    }
    return out;
}

/** Rows a text field needs to show `text` whole on a phone: about 20 characters a row, at least `least`. */
export function rowsFor(text: string, least: number): number {
    const rows = text.split('\n').reduce((sum, line) => sum + Math.ceil(line.length / 20), 0) + 1;
    return Math.max(least, Math.min(rows, 30));
}

/** One phase of the board: its decision point (none for the last) and its drafts per sub-column. */
export interface Column {
    phase: Phase;
    point: number | null;
    working: Summary[];
    ready: Summary[];
}

/** The services as a board (SVC-03): every phase in order, even an empty one, each with both sub-columns. */
export function board(services: Summary[]): Column[] {
    return PHASES.map((phase, index) => {
        const here = services.filter((service) => service.phase === phase);
        return {
            phase,
            point: index + 1 < PHASES.length ? index + 1 : null,
            working: here.filter((service) => service.step !== 'ready'),
            ready: here.filter((service) => service.step === 'ready'),
        };
    });
}

/** The path that marks a draft ready or sends it back to work. */
export function stepPath(id: number, step: 'ready' | 'rework'): string {
    return `${apiPath(id)}/${step}`;
}

/** The path of a service's health metrics. */
export function healthPath(id: number): string {
    return `${apiPath(id)}/health`;
}

/** A number with its unit as a German reader expects it: decimal comma, the unit after a space. */
export function figure(value: number, unit: string): string {
    const number = value.toLocaleString('de-DE', { maximumFractionDigits: 2 });
    return unit === '' ? number : `${number} ${unit}`;
}

/** The target of an indicator in words: "mindestens" or "höchstens" the value; null without a target. */
export function targetText(indicator: Indicator): string | null {
    if (indicator.target === null) return null;
    const side = indicator.direction === 'lower' ? 'höchstens' : 'mindestens';
    return `${side} ${figure(indicator.target, indicator.unit)}`;
}
