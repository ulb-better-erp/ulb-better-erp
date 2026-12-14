import type { UiState } from '../driver/bridge';
import { compact, compactDiff, compactLines } from '../driver/compact';
import type { UiDriver } from '../driver/actors';
import { parse, play } from '../driver/ui';
import { expect, test } from './fixtures';

// The compact state (okf/ai-control/headless.md): every part of the bridge's state has a line, hidden
// controls are counted, a diff names only what moved. Fixed input, no app.

const state = (over: Partial<UiState> = {}): UiState => ({
    schema: 1,
    page: { component: 'tickets/Index', url: '/tickets', title: 'Anfragen' },
    user: 'Ann',
    zone: 'n',
    busy: false,
    actions: [
        { id: 'shell.nav:home', label: 'Start', kind: 'link', enabled: true, visible: true, href: '/' },
        {
            id: 'tickets.take',
            label: 'Übernehmen',
            kind: 'button',
            enabled: false,
            reason: 'Nur Service-Team',
            visible: true,
        },
        { id: 'shell.dark-mode', label: 'Dunkel', kind: 'switch', enabled: true, on: false, visible: true },
        { id: 'shell.menu', label: 'Menü', kind: 'button', enabled: true, visible: false },
    ],
    fields: [
        {
            id: 'login.password',
            label: 'Passwort',
            type: 'password',
            required: true,
            value: '<set>',
            error: 'Falsch',
            editable: true,
            visible: true,
        },
    ],
    messages: [{ kind: 'alert', text: 'Gespeichert' }],
    dialogs: [{ title: 'Schließen?' }],
    ...over,
});

test('every part of the state has its line; hidden controls are counted, not listed', () => {
    expect(compactLines(state())).toEqual([
        '@ tickets/Index /tickets "Anfragen" user="Ann" zone=n',
        'L shell.nav:home "Start" /',
        'B- tickets.take "Übernehmen" !"Nur Service-Team"',
        'T shell.dark-mode "Dunkel" off',
        'F login.password "Passwort" password* ="<set>" !"Falsch"',
        'M alert "Gespeichert"',
        'D "Schließen?"',
        '+ 1 hidden',
    ]);
});

test('a guest, a busy page and a read-only field are marked', () => {
    const text = compact(
        state({
            user: null,
            zone: null,
            busy: true,
            actions: [],
            fields: [
                {
                    id: 'a.b',
                    label: 'B',
                    type: 'text',
                    required: false,
                    value: '',
                    error: null,
                    editable: false,
                    visible: true,
                },
            ],
            messages: [],
            dialogs: [],
        }),
    );
    expect(text).toBe('@ tickets/Index /tickets "Anfragen" user=- zone=- busy\nF- a.b "B" text =""');
});

test('quotes keep app text on one line', () => {
    const line = compactLines(state({ page: { component: 'X', url: '/x', title: 'a "b"\nc' } }))[0];
    expect(line).toContain('"a \\"b\\"\\nc"');
});

test('a diff names what left and came and how much stayed; a new page gets its head line', () => {
    const before = state();
    expect(compactDiff(before, before)).toBe('= unchanged');
    const switched = state({
        actions: before.actions.map((a) => (a.id === 'shell.dark-mode' ? { ...a, on: true } : a)),
    });
    expect(compactDiff(before, switched)).toBe(
        '- T shell.dark-mode "Dunkel" off\n+ T shell.dark-mode "Dunkel" on\n= 6 kept',
    );
    const moved = state({ page: { component: 'Home', url: '/', title: 'Start' }, messages: [], dialogs: [] });
    expect(compactDiff(before, moved)).toBe(
        '@ Home / "Start" user="Ann" zone=n\n- M alert "Gespeichert"\n- D "Schließen?"\n= 5 kept',
    );
});

test('a fill keeps the rest of the line as its value, spaces included', () => {
    expect(parse('fill search.q  Antrag auf Urlaub')).toEqual({
        verb: 'fill',
        args: ['search.q', ' Antrag auf Urlaub'],
    });
    expect(parse('fill search.q')).toEqual({ verb: 'fill', args: ['search.q', ''] });
    expect(parse('press shell.nav:home')).toEqual({ verb: 'press', args: ['shell.nav:home'] });
    expect(parse('state')).toEqual({ verb: 'state', args: [] });
});

/** A driver on fixed states: enough for the command loop, no app. */
function fake(current: UiState): UiDriver {
    const outcome = async () => ({ ok: true, state: current });
    return {
        host: 'headless',
        journal: '',
        open: async () => ({ actor: 'actor-1', state: current }),
        close: async () => {},
        state: async () => current,
        press: outcome,
        fill: outcome,
        navigate: async () => current,
        vitals: async () => ({ lcpMs: null, inpMs: null, cls: null }),
        axe: async () => [],
        serverTimes: () => [],
        problems: () => [],
        shutdown: async () => {},
    };
}

test('the command echo never shows the value of a password field', async () => {
    // Found in review of PR 393: `> fill login.password <value>` went to the output.
    const lines: string[] = [];
    const s = state({
        fields: [
            ...state().fields,
            {
                id: 'login.email',
                label: 'E-Mail',
                type: 'email',
                required: true,
                value: '',
                error: null,
                editable: true,
                visible: true,
            },
        ],
    });
    await play(
        fake(s),
        ['open guest', 'fill login.password geheim-123', 'fill login.email a@example.org', 'fill no.such x'],
        (line) => lines.push(line),
    );
    const out = lines.join('\n');
    expect(out).not.toContain('geheim-123');
    expect(out).toContain('> fill login.password <redacted>');
    expect(out).toContain('> fill login.email a@example.org');
    // An unknown field could be a password field of the next page: its value is not shown either.
    expect(out).toContain('> fill no.such <redacted>');
});
