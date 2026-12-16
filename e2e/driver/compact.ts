import type { UiState } from './bridge.ts';

// The compact state (okf/ai-control/headless.md): the bridge's state as a few short lines, so an
// agent reads a page for a fraction of the tokens of the JSON. Pure functions, unit-tested in
// tests/compact.spec.ts. Hidden controls are counted, not listed: a person cannot use them either.
//
//   @ tickets/Index /tickets "Anfragen" user=E2E zone=n
//   L shell.nav:home "Start" /
//   B- tickets.take "Übernehmen" !"Nur für das Service-Team"
//   T shell.dark-mode "Dunkel" on
//   F search.q "Suche" text* ="" !"Pflichtfeld"
//   M alert "Gespeichert"
//   D "Ticket schließen"
//   + 3 hidden

const KIND: Record<string, string> = { link: 'L', button: 'B', submit: 'S', switch: 'T' };

const quote = (text: string) => JSON.stringify(text);

export function compactLines(state: UiState): string[] {
    const head = [
        '@',
        state.page.component,
        state.page.url,
        quote(state.page.title),
        `user=${state.user === null ? '-' : quote(state.user)}`,
        `zone=${state.zone ?? '-'}`,
    ];
    if (state.busy) head.push('busy');
    const lines = [head.join(' ')];
    let hidden = 0;
    for (const action of state.actions) {
        if (!action.visible) {
            hidden++;
            continue;
        }
        const parts = [
            `${KIND[action.kind] ?? action.kind}${action.enabled ? '' : '-'}`,
            action.id,
            quote(action.label),
        ];
        if (action.href !== undefined) parts.push(action.href);
        if (action.on !== undefined) parts.push(action.on ? 'on' : 'off');
        if (action.reason !== undefined) parts.push(`!${quote(action.reason)}`);
        lines.push(parts.join(' '));
    }
    for (const field of state.fields) {
        if (!field.visible) {
            hidden++;
            continue;
        }
        const parts = [
            `F${field.editable ? '' : '-'}`,
            field.id,
            quote(field.label),
            `${field.type}${field.required ? '*' : ''}`,
        ];
        parts.push(`=${quote(field.value)}`);
        if (field.error !== null) parts.push(`!${quote(field.error)}`);
        lines.push(parts.join(' '));
    }
    for (const message of state.messages) lines.push(`M ${message.kind} ${quote(message.text)}`);
    for (const dialog of state.dialogs) lines.push(`D ${quote(dialog.title)}`);
    if (hidden > 0) lines.push(`+ ${hidden} hidden`);
    return lines;
}

export function compact(state: UiState): string {
    return compactLines(state).join('\n');
}

/**
 * What changed since the last state: the head line when the page changed, `-` lines that left, `+` lines
 * that came, and how many stayed (`= 14 kept`, the shell on a new page). `= unchanged` when nothing moved.
 */
export function compactDiff(before: UiState, after: UiState): string {
    const old = compactLines(before);
    const next = compactLines(after);
    const gone = old.slice(1).filter((line) => !next.includes(line));
    const came = next.slice(1).filter((line) => !old.includes(line));
    const kept = next.length - 1 - came.length;
    if (old[0] === next[0] && gone.length === 0 && came.length === 0) return '= unchanged';
    return [
        ...(old[0] === next[0] ? [] : [next[0]!]),
        ...gone.map((line) => `- ${line}`),
        ...came.map((line) => `+ ${line}`),
        ...(kept > 0 ? [`= ${kept} kept`] : []),
    ].join('\n');
}
