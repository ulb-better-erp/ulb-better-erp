import { describe, expect, it } from 'vitest';

import { commands } from '../http/command';
import { Bridge, type Host, SCHEMA, installBridge, type UiBridgeApi } from './bridge';
import { UiRegistry } from './registry';

interface Fake {
    isConnected: boolean;
    clicks: number;
    click(): void;
    value?: string;
    disabled?: boolean;
    readOnly?: boolean;
    hidden?: boolean;
}

function fake(extra: Partial<Fake> = {}): Fake {
    return {
        isConnected: true,
        clicks: 0,
        click() {
            this.clicks++;
        },
        ...extra,
    };
}

function setup() {
    const registry = new UiRegistry();
    const host: Host & { values: string[] } = {
        values: [],
        title: () => 'Start',
        messages: () => [{ kind: 'alert', text: 'Falsches Passwort' }],
        dialogs: () => [],
        visible: (element) => !(element as unknown as Fake).hidden,
        setValue(element, value) {
            (element as unknown as Fake).value = value;
            this.values.push(value);
        },
        frame: () => Promise.resolve(),
        locate: (element) => ({
            x: 10,
            y: 20,
            covered: Boolean((element as unknown as Fake & { covered?: boolean }).covered),
        }),
    };
    const bridge = new Bridge(registry, host);
    bridge.navigated({ component: 'Home', url: '/', props: { auth: { user: { name: 'Ada' } }, zone: 'n' } });
    const el = (f: Fake) => () => f as unknown as Element;
    return { registry, host, bridge, el };
}

describe('UI bridge', () => {
    it('returns page, user, actions with enabled state and reason, fields and messages, no HTML', () => {
        const { registry, bridge, el } = setup();
        registry.actions.register(
            { id: 'shell.logout', label: 'Abmelden', kind: 'button', disabledReason: null },
            el(fake()),
        );
        registry.actions.register(
            { id: 'login.submit', label: 'Anmelden', kind: 'submit', disabledReason: 'Wird gesendet …' },
            el(fake()),
        );
        registry.actions.register(
            { id: 'shell.dark-mode', label: 'Dunkles Design', kind: 'switch', disabledReason: null, on: false },
            el(fake({ hidden: true })),
        );
        registry.fields.register(
            { id: 'login.password', label: 'Passwort', type: 'password', required: true, error: null },
            el(fake({ value: 'geheim' })),
        );
        registry.fields.register(
            { id: 'shell.search', label: 'Suche', type: 'search', required: false, error: 'zu lang' },
            el(fake({ value: 'Antrag', readOnly: true })),
        );
        expect(bridge.state()).toEqual({
            schema: SCHEMA,
            page: { component: 'Home', url: '/', title: 'Start' },
            user: 'Ada',
            zone: 'n',
            busy: false,
            actions: [
                { id: 'shell.logout', label: 'Abmelden', kind: 'button', enabled: true, visible: true },
                {
                    id: 'login.submit',
                    label: 'Anmelden',
                    kind: 'submit',
                    enabled: false,
                    reason: 'Wird gesendet …',
                    visible: true,
                },
                {
                    id: 'shell.dark-mode',
                    label: 'Dunkles Design',
                    kind: 'switch',
                    enabled: true,
                    on: false,
                    visible: false,
                },
            ],
            fields: [
                {
                    id: 'login.password',
                    label: 'Passwort',
                    type: 'password',
                    required: true,
                    value: '<set>',
                    error: null,
                    editable: true,
                    visible: true,
                },
                {
                    id: 'shell.search',
                    label: 'Suche',
                    type: 'search',
                    required: false,
                    value: 'Antrag',
                    error: 'zu lang',
                    editable: false,
                    visible: true,
                },
            ],
            messages: [{ kind: 'alert', text: 'Falsches Passwort' }],
            dialogs: [],
        });
    });

    it('refuses to press unknown, disabled, hidden and detached actions and never clicks them', async () => {
        const { registry, bridge, el } = setup();
        const disabled = fake();
        const hidden = fake({ hidden: true });
        const detached = fake({ isConnected: false });
        registry.actions.register(
            { id: 'a.disabled', label: 'x', kind: 'button', disabledReason: 'Keine Rechte' },
            el(disabled),
        );
        registry.actions.register({ id: 'a.hidden', label: 'x', kind: 'button', disabledReason: null }, el(hidden));
        registry.actions.register({ id: 'a.detached', label: 'x', kind: 'button', disabledReason: null }, el(detached));

        expect(await bridge.press('a.missing')).toMatchObject({ ok: false, refused: 'unknown' });
        expect(await bridge.press('a.disabled')).toMatchObject({
            ok: false,
            refused: 'disabled',
            reason: 'Keine Rechte',
        });
        expect(await bridge.press('a.hidden')).toMatchObject({ ok: false, refused: 'not_visible' });
        expect(await bridge.press('a.detached')).toMatchObject({ ok: false, refused: 'not_visible' });
        expect([disabled.clicks, hidden.clicks, detached.clicks]).toEqual([0, 0, 0]);
    });

    it('clicks an enabled action and returns the state after the request finished', async () => {
        const { registry, bridge, el } = setup();
        const button = fake();
        button.click = function () {
            this.clicks++;
            bridge.started();
            void Promise.resolve().then(() => {
                bridge.navigated({ component: 'auth/Login', url: '/login', props: {} });
                bridge.finished();
            });
        };
        registry.actions.register(
            { id: 'shell.logout', label: 'Abmelden', kind: 'button', disabledReason: null },
            el(button),
        );
        const outcome = await bridge.press('shell.logout');
        expect(button.clicks).toBe(1);
        expect(outcome.ok).toBe(true);
        expect(outcome.state.page.component).toBe('auth/Login');
        expect(outcome.state.busy).toBe(false);
        expect(outcome.state.user).toBeNull();
    });

    it('fills editable fields only', async () => {
        const { registry, host, bridge, el } = setup();
        registry.fields.register(
            { id: 'login.email', label: 'E-Mail', type: 'email', required: true, error: null },
            el(fake({ value: '' })),
        );
        registry.fields.register(
            { id: 'a.locked', label: 'x', type: 'text', required: false, error: null },
            el(fake({ disabled: true })),
        );
        const outcome = await bridge.fill('login.email', 'ada@example.org');
        expect(outcome.ok && outcome.state.fields[0]?.value).toBe('ada@example.org');
        expect(await bridge.fill('a.locked', 'x')).toMatchObject({ ok: false, refused: 'not_editable' });
        expect(await bridge.fill('a.missing', 'x')).toMatchObject({ ok: false, refused: 'unknown' });
        expect(host.values).toEqual(['ada@example.org']);
    });

    it('gives the point for a trusted click, or refuses a disabled, covered or locked target', () => {
        const { registry, bridge, el } = setup();
        registry.actions.register({ id: 'a.ok', label: 'x', kind: 'button', disabledReason: null }, el(fake()));
        registry.actions.register(
            { id: 'a.off', label: 'x', kind: 'button', disabledReason: 'WIP-Grenze erreicht' },
            el(fake()),
        );
        const covered = { ...fake(), covered: true };
        registry.actions.register({ id: 'a.covered', label: 'x', kind: 'button', disabledReason: null }, el(covered));
        registry.fields.register(
            { id: 'a.locked', label: 'x', type: 'text', required: false, error: null },
            el(fake({ readOnly: true })),
        );
        expect(bridge.target('action', 'a.ok')).toEqual({ ok: true, x: 10, y: 20 });
        expect(bridge.target('action', 'a.off')).toMatchObject({
            ok: false,
            refused: 'disabled',
            reason: 'WIP-Grenze erreicht',
        });
        expect(bridge.target('action', 'a.covered')).toMatchObject({ ok: false, refused: 'covered' });
        expect(bridge.target('field', 'a.locked')).toMatchObject({ ok: false, refused: 'not_editable' });
        expect(bridge.target('field', 'a.ok')).toMatchObject({ ok: false, refused: 'unknown' });
    });

    it('reports busy while a request is in flight and times out waiting for it', async () => {
        const { bridge } = setup();
        bridge.started();
        expect(bridge.state().busy).toBe(true);
        expect(await bridge.waitIdle(0)).toBe(false);
        bridge.finished();
        bridge.finished();
        expect(bridge.state().busy).toBe(false);
        expect(await bridge.waitIdle()).toBe(true);
    });

    it('counts a command in flight like a page visit, so a press waits for a save (#414)', async () => {
        const win = {
            requestAnimationFrame: (callback: () => void) => setTimeout(callback, 0),
        } as unknown as Window & {
            __ulbUi?: UiBridgeApi;
        };
        installBridge(win, { on: () => () => undefined }, new UiRegistry());
        commands.dispatchEvent(new Event('start'));
        expect(await win.__ulbUi!.waitIdle(0)).toBe(false);
        commands.dispatchEvent(new Event('finish'));
        expect(await win.__ulbUi!.waitIdle()).toBe(true);
    });
});
