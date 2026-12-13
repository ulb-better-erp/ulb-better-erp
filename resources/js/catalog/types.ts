// What the catalog pages receive (issue 336; crates/bundles/software-catalog/src/view.rs).
import type { TextKey } from '../i18n';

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
    relations: RelationView[];
    not_shown: string[];
    yaml: string;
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
