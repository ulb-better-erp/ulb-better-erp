// The board definition form (#219, BRF-01, BRF-03): columns from up to three fields, every value or a
// chosen subset, and one filter condition. Tuples in mode "manual" and filters over several fields are
// set through REST and MCP; the form keeps them when it does not show them.

/** A value of a field on this board; `null` is "Ohne Wert". */
export interface FieldValue {
    key: string | null;
    label: string;
}

/** A field of the catalogue (`board.definition.show`). */
export interface FieldInfo {
    key: string;
    label: string;
    multi: boolean;
    values: FieldValue[];
}

export interface Condition {
    field: string;
    values: (string | null)[];
}

export interface Definition {
    axis: { fields: string[]; mode: 'all' | 'manual'; subset: (string | null)[][] } | null;
    filter: Condition[];
}

/** The answer of `board.definition.show`. */
export interface DefinitionInfo {
    version: number;
    definition: Definition;
    fields: FieldInfo[];
    history: { version: number; at: string }[];
}

/** What the form edits. */
export interface Form {
    /** Axis fields in order; empty: columns set up by hand. */
    fields: string[];
    mode: 'all' | 'manual';
    /** Mode manual with one field: the chosen values in order. */
    subset: (string | null)[];
    /** One filter condition: its field (`''` none) and allowed values. */
    filterField: string;
    filterValues: (string | null)[];
}

/** The form for a stored definition. */
export function formOf(definition: Definition): Form {
    const axis = definition.axis;
    const condition = definition.filter[0];
    return {
        fields: axis?.fields ?? [],
        mode: axis?.mode ?? 'all',
        subset: axis && axis.fields.length === 1 ? axis.subset.map((key) => key[0] ?? null) : [],
        filterField: condition?.field ?? '',
        filterValues: condition?.values ?? [],
    };
}

/** The definition the form asks for; conditions beyond the first, which the form does not show, stay. */
export function definitionOf(form: Form, stored: Definition): Definition {
    const fields = form.fields.filter((field) => field !== '');
    const manual = form.mode === 'manual' && fields.length > 0;
    const keepSubset = manual && fields.length > 1 && stored.axis?.fields.join() === fields.join();
    const axis =
        fields.length === 0
            ? null
            : {
                  fields,
                  mode: manual ? ('manual' as const) : ('all' as const),
                  subset: !manual ? [] : keepSubset ? (stored.axis?.subset ?? []) : form.subset.map((value) => [value]),
              };
    const first = form.filterField === '' ? [] : [{ field: form.filterField, values: form.filterValues }];
    return { axis, filter: [...first, ...stored.filter.slice(1)] };
}

/** Adds `value` to `list` or takes it out, keeping the order of `all`. */
export function toggled(list: (string | null)[], value: string | null, all: FieldValue[]): (string | null)[] {
    const next = list.includes(value) ? list.filter((item) => item !== value) : [...list, value];
    return all.map((option) => option.key).filter((key) => next.includes(key));
}

/** The path of the definition commands. */
export function definitionPath(space: number): string {
    return `/api/board/spaces/${space}/definition`;
}
