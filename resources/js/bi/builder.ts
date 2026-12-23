import type { Answer, ChartSpec, Kind } from './chart';

/**
 * The manual builder (#414, BI-12): a form writes the same spec `ulb-dashboard/1` as the chat and the
 * files, and the same validator checks it. Nothing here decides what is valid; the server's answer
 * names every refusal with its path.
 */

export const SPEC = 'ulb-dashboard/1';

export interface TileQuery {
    model: string;
    measures: string[];
    dimensions?: string[];
    time?: { grain: string; range?: string };
}

export interface Tile {
    id: string;
    title: string;
    query: TileQuery;
    chart: ChartSpec;
}

export interface Spec {
    spec: string;
    title: string;
    filters?: { dimension: string; default: string | null }[];
    tiles: Tile[];
}

export interface Field {
    name: string;
    description: string;
    aggregate?: string;
}

export interface ModelView {
    name: string;
    description: string;
    dataset: string;
    time_grains: string[];
    dimensions: Field[];
    measures: Field[];
}

export interface SpecError {
    path: string;
    rule: string;
    message: string;
}

export interface TileAnswer {
    id: string;
    answer?: Answer;
    status?: number;
}

/** What the builder's tile form holds; empty text means "none". */
export interface TileForm {
    title: string;
    model: string;
    measure: string;
    dimension: string;
    grain: string;
    kind: Kind;
}

/** The kinds the form offers; a scatter needs two measures and is written in the JSON panel. */
export const FORM_KINDS: Kind[] = ['line', 'area', 'bar', 'stacked_bar', 'kpi', 'pie', 'heatmap', 'table'];

export function emptySpec(title: string): Spec {
    return { spec: SPEC, title, tiles: [] };
}

/** The first id `t<n>` no tile of `spec` has. */
export function nextId(spec: Spec): string {
    const taken = new Set(spec.tiles.map((tile) => tile.id));
    let number = 1;
    while (taken.has(`t${number}`)) number += 1;
    return `t${number}`;
}

/** Where the form's fields go in the chart block of each kind. */
function chartOf(form: TileForm): ChartSpec {
    const dimension = form.dimension === '' ? null : form.dimension;
    const category = form.grain === '' ? dimension : 'time';
    switch (form.kind) {
        case 'kpi':
            return { kind: 'kpi', y: form.measure };
        case 'line':
        case 'area':
            return { kind: form.kind, x: 'time', y: form.measure, color: dimension };
        case 'bar':
            return { kind: 'bar', x: category, y: form.measure, color: form.grain === '' ? null : dimension };
        case 'stacked_bar':
            return { kind: 'stacked_bar', x: category, y: form.measure, color: dimension };
        case 'pie':
            return { kind: 'pie', y: form.measure, color: dimension };
        case 'heatmap':
            return { kind: 'heatmap', x: category, y: dimension, color: form.measure };
        default:
            return { kind: form.kind };
    }
}

/** The tile the form describes, with `id`; empty parts are left out. */
export function tileOf(form: TileForm, id: string): Tile {
    const query: TileQuery = { model: form.model, measures: form.measure === '' ? [] : [form.measure] };
    if (form.dimension !== '' && form.kind !== 'kpi') query.dimensions = [form.dimension];
    if (form.grain !== '' && form.kind !== 'kpi' && form.kind !== 'pie')
        query.time = { grain: form.grain, range: 'last_90_days' };
    const chart = Object.fromEntries(
        Object.entries(chartOf(form)).filter(([, value]) => value !== null),
    ) as unknown as ChartSpec;
    return { id, title: form.title, query, chart };
}

/** `spec` with the form's tile added at the end. */
export function withTile(spec: Spec, form: TileForm): Spec {
    return { ...spec, tiles: [...spec.tiles, tileOf(form, nextId(spec))] };
}

/** `spec` without the tile `id`. */
export function withoutTile(spec: Spec, id: string): Spec {
    return { ...spec, tiles: spec.tiles.filter((tile) => tile.id !== id) };
}

/** The JSON panel's text as a spec, or why it is none. */
export function parseSpec(text: string): { spec: Spec } | { error: string } {
    try {
        const value: unknown = JSON.parse(text);
        if (typeof value !== 'object' || value === null || Array.isArray(value)) return { error: 'object' };
        return { spec: value as Spec };
    } catch {
        return { error: 'json' };
    }
}

/** The address of a dashboard with the chosen filter values. */
export function dashboardPath(id: number, chosen: Record<string, string> = {}): string {
    const query = new URLSearchParams(Object.entries(chosen).filter(([, value]) => value !== '')).toString();
    return `/bi/dashboards/${id}${query === '' ? '' : `?${query}`}`;
}
