// What the catalog pages receive (issue 336; crates/bundles/software-catalog/src/view.rs).
import type { TextKey } from '../i18n';
import type { ChangeView } from './change';

export interface Summary {
    ref: string;
    kind: string;
    kind_label: string;
    namespace: string;
    name: string;
    title: string;
    description: string | null;
    type: string | null;
    lifecycle: string | null;
    owner: string | null;
    part_of: string | null;
    tags: string[];
}

/** A row of the list: the entity and how many of its connections are suspended (issue 369). */
export interface Listed extends Summary {
    suspended_connections: number;
    /** Its confidentiality classes, one per group of the definition (CLS-01.6). */
    classes: ClassView[];
}

/** One class group of an entity: data, code, KPIs, docs or a further one of the definition. */
export interface ClassView {
    key: string;
    label: string;
    class: string;
}

/** A link of a service to a connection kind, as its page shows it (issue 369). */
export interface ConnectionView {
    kind: string;
    state: 'linked' | 'suspended';
    reason: string | null;
}

export interface Facets {
    kinds: string[];
    owners: string[];
    part_of: string[];
    lifecycles: string[];
    types: string[];
}

export type Relation =
    | 'ownedBy'
    | 'ownerOf'
    | 'partOf'
    | 'hasPart'
    | 'dependsOn'
    | 'dependencyOf'
    | 'providesApi'
    | 'apiProvidedBy'
    | 'consumesApi'
    | 'apiConsumedBy';

export interface RelationView {
    relation: Relation;
    target: string;
    title: string | null;
}

export interface Detail extends Summary {
    links: { url: string; title: string }[];
    other_links: string[];
    annotations: [string, string][];
    labels: [string, string][];
    file_url: string | null;
    edit_url: string | null;
    relations: RelationView[];
    not_shown: string[];
    yaml: string;
}

export type SourceState = 'read' | 'missing' | 'broken' | 'gone';

// A place entities are read from (issue 337): a GitLab project's file or the demo set.
export interface SourceView {
    source: string;
    path: string;
    web_url: string | null;
    team: string | null;
    state: SourceState;
    problem: string | null;
    refused: string[];
    conflicts: string[];
}

export interface Shown extends Detail {
    origin: SourceView | null;
    orphan: boolean;
    conflicts_with: string[];
    meta: MetaView;
    changes: ChangeView[];
    may_change: boolean;
    /** Whether the entity names docs (`backstage.io/techdocs-ref`, issue 340). */
    has_docs: boolean;
    connections: ConnectionView[];
}

export const stateLabels: Record<SourceState, TextKey> = {
    read: 'catalog.stateLabel.read',
    missing: 'catalog.stateLabel.missing',
    broken: 'catalog.stateLabel.broken',
    gone: 'catalog.stateLabel.gone',
};

/** Why an entity is an orphan, by the state of its source; `null` for a source that is read. */
export function orphanText(state: SourceState): TextKey | null {
    switch (state) {
        case 'missing':
            return 'catalog.orphan.missing';
        case 'broken':
            return 'catalog.orphan.broken';
        case 'gone':
            return 'catalog.orphan.gone';
        default:
            return null;
    }
}

export type Filter = Partial<Record<'kind' | 'owner' | 'part_of' | 'lifecycle' | 'type' | 'q', string>>;

const kindLabels: Record<string, TextKey> = {
    domain: 'catalog.kind.domain',
    system: 'catalog.kind.system',
    component: 'catalog.kind.component',
    api: 'catalog.kind.api',
    resource: 'catalog.kind.resource',
};

/** The German name of a shown kind; other kinds keep the name their file gives. */
export function kindKey(kind: string): TextKey | null {
    return kindLabels[kind] ?? null;
}

export const relationLabels: Record<Relation, TextKey> = {
    ownedBy: 'catalog.relation.ownedBy',
    ownerOf: 'catalog.relation.ownerOf',
    partOf: 'catalog.relation.partOf',
    hasPart: 'catalog.relation.hasPart',
    dependsOn: 'catalog.relation.dependsOn',
    dependencyOf: 'catalog.relation.dependencyOf',
    providesApi: 'catalog.relation.providesApi',
    apiProvidedBy: 'catalog.relation.apiProvidedBy',
    consumesApi: 'catalog.relation.consumesApi',
    apiConsumedBy: 'catalog.relation.apiConsumedBy',
};

/** The page of a full reference `kind:namespace/name`, each part encoded. */
export function entityPath(reference: string): string {
    const colon = reference.indexOf(':');
    const slash = reference.indexOf('/', colon + 1);
    const parts = [reference.slice(0, colon), reference.slice(colon + 1, slash), reference.slice(slash + 1)];
    return `/catalog/${parts.map(encodeURIComponent).join('/')}`;
}

/** The list with `filter`, one field changed (`null` removes it). */
export function listPath(filter: Filter, change: Filter | Record<string, null> = {}): string {
    const merged: Record<string, string | null | undefined> = {
        ...filter,
        ...change,
    };
    const query = Object.entries(merged)
        .filter((entry): entry is [string, string] => typeof entry[1] === 'string' && entry[1] !== '')
        .map(([key, value]) => `${key}=${encodeURIComponent(value)}`);
    return query.length === 0 ? '/catalog' : `/catalog?${query.join('&')}`;
}

/** The name part of a full reference, for short display: `group:default/katalog` is `katalog`. */
export function shortName(reference: string): string {
    return reference.slice(reference.indexOf('/') + 1);
}

// The extra information of an entity (issue 338): fields defined as data in catalog-entity-meta.json.
export type MetaField =
    | { key: string; label: string; required: boolean; default: unknown; type: 'text'; max_length: number | null }
    | { key: string; label: string; required: boolean; default: unknown; type: 'select'; options: string[] }
    | {
          key: string;
          label: string;
          required: boolean;
          default: unknown;
          type: 'confidentiality';
          options: string[];
          governs?: 'entry' | 'docs' | 'data' | 'kpi';
          default_from?: string;
      }
    | { key: string; label: string; required: boolean; default: unknown; type: 'org_unit' }
    | { key: string; label: string; required: boolean; default: unknown; type: 'stakeholders' };

export interface MetaDefinition {
    name: string;
    label: string;
    description: string;
    fields: MetaField[];
}

/** A unit or person; a person the viewer does not see has neither id nor name. */
export interface PartyView {
    kind: 'person' | 'unit';
    id: number | null;
    name: string | null;
}

export interface StakeholderView {
    field: string;
    party: PartyView;
    role: string;
}

export interface MetaView {
    definition: MetaDefinition;
    values: Record<string, unknown>;
    units: Record<string, string>;
    stakeholders: StakeholderView[];
    problems: string[];
    may_edit: boolean;
    /** A class change from or to V3 that waits for a second person (CLS-01.7); only for who may edit. */
    pending: PendingView | null;
}

export interface PendingView {
    requested_by: string | null;
    own: boolean;
    may_approve: boolean;
    changes: { key: string; label: string; before: string; after: string }[];
}

export interface Choice {
    id: number;
    name: string;
}

/** What the edit form offers: every unit, and the persons the editor sees. */
export interface Choices {
    units: Choice[];
    persons: Choice[];
}

/** One stakeholder row of the form: `unit:3` or `person:5` (empty = not chosen yet) and the role. */
export interface StakeholderRow {
    party: string;
    role: string;
}

export interface MetaForm {
    scalars: Record<string, string>;
    rows: Record<string, StakeholderRow[]>;
}

/** A stored scalar as text: strings and numbers as they are, anything else as JSON. */
function asText(value: unknown): string {
    if (value === undefined || value === null) return '';
    if (typeof value === 'string') return value;
    if (typeof value === 'number' || typeof value === 'boolean') return `${value}`;
    return JSON.stringify(value);
}

/** The text a stored value is shown as: a unit's name for an org_unit field, else the value itself. */
export function shownValue(field: MetaField, meta: MetaView): string | null {
    const value = asText(meta.values[field.key]);
    if (value === '') return null;
    if (field.type === 'org_unit') return meta.units[value] ?? value;
    return value;
}

/** The form filled from what is stored; persons the editor does not see are not in it (the server keeps them). */
export function formOf(meta: MetaView): MetaForm {
    const form: MetaForm = { scalars: {}, rows: {} };
    for (const field of meta.definition.fields) {
        if (field.type === 'stakeholders') {
            form.rows[field.key] = meta.stakeholders
                .filter((view) => view.field === field.key && view.party.id !== null)
                .map((view) => ({ party: `${view.party.kind}:${view.party.id}`, role: view.role }));
        } else {
            form.scalars[field.key] = asText(meta.values[field.key]);
        }
    }
    return form;
}

/** The input of `software_catalog.meta.update`: empty fields and rows without a party are left out. */
export function valuesOf(definition: MetaDefinition, form: MetaForm): Record<string, unknown> {
    const values: Record<string, unknown> = {};
    for (const field of definition.fields) {
        if (field.type === 'stakeholders') {
            const rows = (form.rows[field.key] ?? []).flatMap((row) => {
                const [kind, id] = row.party.split(':');
                if ((kind !== 'unit' && kind !== 'person') || id === undefined || id === '') return [];
                return [{ [kind]: Number(id), role: row.role.trim() }];
            });
            if (rows.length > 0) values[field.key] = rows;
            continue;
        }
        const value = (form.scalars[field.key] ?? '').trim();
        if (value === '') continue;
        values[field.key] = field.type === 'org_unit' ? Number(value) : value;
    }
    return values;
}

/** The address of `software_catalog.meta.update` for a full reference `kind:namespace/name`. */
export function metaPath(reference: string): string {
    return `/api${entityPath(reference)}/meta`;
}

/** Where a waiting class change is approved (POST) or withdrawn (DELETE). */
export function requestPath(reference: string, approve: boolean): string {
    return `${metaPath(reference)}/${approve ? 'approve' : 'request'}`;
}
