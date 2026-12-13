// The change form of an entity (issue 339): fields per kind from the server, values as the form holds them,
// and only the changed fields sent. The server checks everything again and writes the YAML itself.
import type { TextKey } from '../i18n';
import { entityPath } from './types';

export type FieldShape =
    | { shape: 'text' }
    | { shape: 'long_text' }
    | { shape: 'tags' }
    | { shape: 'links' }
    | { shape: 'ref'; default_kind: string | null; kinds: string[] }
    | { shape: 'refs'; default_kind: string | null; kinds: string[] };

export type ChangeField = FieldShape & { path: string; required: boolean; value: unknown };

export interface Suggestion {
    ref: string;
    title: string;
}

export interface ChangeForm {
    fields: ChangeField[];
    suggestions: Suggestion[];
}

export type ChangeState = 'pending' | 'opened' | 'merged' | 'closed' | 'failed';

export interface ChangeView {
    number: number;
    state: ChangeState;
    url: string | null;
    problem: string | null;
}

export interface LinkRow {
    url: string;
    title: string;
}

/** What the form holds per field: text, a list of texts, or link rows. */
export type FormValue = string | string[] | LinkRow[];

export const changeStateLabels: Record<ChangeState, TextKey> = {
    pending: 'catalog.change.state.pending',
    opened: 'catalog.change.state.opened',
    merged: 'catalog.change.state.merged',
    closed: 'catalog.change.state.closed',
    failed: 'catalog.change.state.failed',
};

const fieldLabels: Record<string, TextKey> = {
    'metadata.title': 'catalog.change.field.title',
    'metadata.description': 'catalog.change.field.description',
    'metadata.tags': 'catalog.change.field.tags',
    'metadata.links': 'catalog.change.field.links',
    'spec.type': 'catalog.field.type',
    'spec.lifecycle': 'catalog.field.lifecycle',
    'spec.owner': 'catalog.field.owner',
    'spec.system': 'catalog.change.field.system',
    'spec.domain': 'catalog.change.field.domain',
    'spec.subdomainOf': 'catalog.change.field.subdomainOf',
    'spec.subcomponentOf': 'catalog.change.field.subcomponentOf',
    'spec.providesApis': 'catalog.relation.providesApi',
    'spec.consumesApis': 'catalog.relation.consumesApi',
    'spec.dependsOn': 'catalog.relation.dependsOn',
    'spec.dependencyOf': 'catalog.relation.dependencyOf',
};

/** The German label of a field; a field the client does not know keeps its path. */
export function fieldLabel(path: string): TextKey | null {
    return fieldLabels[path] ?? null;
}

function texts(value: unknown): string[] {
    return Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [];
}

/** The form's value of a field from the stored one. */
export function formValue(field: ChangeField): FormValue {
    switch (field.shape) {
        case 'tags':
        case 'refs':
            return texts(field.value);
        case 'links':
            return Array.isArray(field.value)
                ? field.value.map((link: unknown) => {
                      const row = (link ?? {}) as { url?: unknown; title?: unknown };
                      return {
                          url: typeof row.url === 'string' ? row.url : '',
                          title: typeof row.title === 'string' ? row.title : '',
                      };
                  })
                : [];
        default:
            return typeof field.value === 'string' ? field.value : '';
    }
}

/** Tags typed as one line, split at commas and spaces. */
export function tagsOf(text: string): string[] {
    return text
        .split(/[\s,]+/)
        .map((tag) => tag.trim())
        .filter((tag) => tag !== '');
}

/** The suggestions a reference field offers: entities of the kinds it takes (all for none). */
export function suggestionsFor(field: ChangeField, suggestions: Suggestion[]): Suggestion[] {
    if (field.shape !== 'ref' && field.shape !== 'refs') return [];
    if (field.kinds.length === 0) return suggestions;
    return suggestions.filter((suggestion) =>
        field.kinds.includes(suggestion.ref.slice(0, suggestion.ref.indexOf(':'))),
    );
}

function same(left: FormValue, right: FormValue): boolean {
    return JSON.stringify(left) === JSON.stringify(right);
}

/** The input of `software_catalog.change`: only the fields the form changed. */
export function changedFields(fields: ChangeField[], values: Record<string, FormValue>): Record<string, FormValue> {
    const changed: Record<string, FormValue> = {};
    for (const field of fields) {
        const value = values[field.path];
        if (value !== undefined && !same(value, formValue(field))) changed[field.path] = value;
    }
    return changed;
}

/** The address of `software_catalog.change` for a full reference. */
export function changePath(reference: string): string {
    return `/api${entityPath(reference)}/changes`;
}
