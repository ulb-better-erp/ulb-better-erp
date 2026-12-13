// Pure helpers of the keyboard and pointer walk (#227), unit-tested in keyboard-walk.spec.ts.

/** The bridge's view of a control, as far as the walk needs it. */
export interface Listed {
    actions: { id: string; enabled: boolean; visible: boolean }[];
    fields: { id: string; editable: boolean; visible: boolean }[];
}

/**
 * The IDs Tab must reach: enabled visible actions and editable visible fields. A disabled field
 * (e.g. the upload of a space the viewer may only read) is not focusable, so it is not expected.
 */
export function tabStops(state: Listed): string[] {
    return [
        ...state.actions.filter((action) => action.enabled && action.visible).map((action) => action.id),
        ...state.fields.filter((field) => field.visible && field.editable).map((field) => field.id),
    ];
}

export interface Box {
    width: number;
    height: number;
}

/** WCAG 2.5.8: a target is at least 24 x 24 CSS px, unless it sits inline in running text. */
export function targetTooSmall(box: Box, inRunningText: boolean): boolean {
    if (inRunningText) return false;
    return box.width < 24 - 0.01 || box.height < 24 - 0.01;
}

/**
 * Compares the IDs Tab reached with the IDs the bridge lists in DOM order (WCAG 2.1.1, 2.4.3):
 * every listed ID reached, none twice, and in the listed order. Reached IDs outside the list
 * (a field the bridge does not count, the chat) are ignored.
 */
export function focusOrderProblems(expected: string[], reached: string[]): string[] {
    const problems: string[] = [];
    const relevant = reached.filter((id) => expected.includes(id));
    for (const id of expected) if (!relevant.includes(id)) problems.push(`${id} not reachable by Tab`);
    for (const id of new Set(relevant)) {
        if (relevant.filter((other) => other === id).length > 1) problems.push(`${id} reached twice`);
    }
    const order = [...new Set(relevant)];
    const listed = expected.filter((id) => order.includes(id));
    if (problems.length === 0 && order.join(' ') !== listed.join(' ')) {
        problems.push(`Tab order ${order.join(', ')} differs from DOM order ${listed.join(', ')}`);
    }
    return problems;
}
