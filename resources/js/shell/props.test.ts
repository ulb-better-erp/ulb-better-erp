import { describe, expect, it } from 'vitest';

import { bundleEntriesOf, demoAccountsOf, spacesOf, userId, userName, zoneLinkOf, zoneOf } from './props';

describe('zoneOf', () => {
    it('is v3 only when the server says so', () => {
        expect(zoneOf({ zone: 'v3' })).toBe('v3');
        expect(zoneOf({ zone: 'V3' })).toBe('v3');
        expect(zoneOf({ zone: 'n' })).toBe('n');
        expect(zoneOf({})).toBe('n');
        expect(zoneOf({ zone: 3 })).toBe('n');
    });
});

describe('userName', () => {
    it('reads auth.user.name', () => {
        expect(userName({ auth: { user: { name: 'Erika' } } })).toBe('Erika');
    });

    it('is nothing without a signed-in user', () => {
        expect(userName({})).toBeNull();
        expect(userName({ auth: { user: null } })).toBeNull();
        expect(userName({ auth: { user: { name: '' } } })).toBeNull();
        expect(userName({ auth: { user: { name: 7 } } })).toBeNull();
    });
});

describe('spacesOf', () => {
    it('turns the shared prop into navigation entries in the given order', () => {
        expect(
            spacesOf({
                spaces: [
                    { id: 2, name: 'alpha' },
                    { id: 1, name: 'Zeta' },
                ],
            }),
        ).toEqual([
            { id: 2, name: 'alpha', href: '/spaces/2' },
            { id: 1, name: 'Zeta', href: '/spaces/1' },
        ]);
    });

    it('drops malformed entries and missing props', () => {
        expect(spacesOf({})).toEqual([]);
        expect(spacesOf({ spaces: 'x' })).toEqual([]);
        expect(
            spacesOf({ spaces: [null, { id: '1', name: 'a' }, { id: 1.5, name: 'b' }, { id: 3, name: '' }] }),
        ).toEqual([]);
    });
});

describe('zoneLinkOf', () => {
    it('takes only http(s) addresses', () => {
        expect(zoneLinkOf({ zoneLink: 'https://v3.example.test' })).toBe('https://v3.example.test');
        expect(zoneLinkOf({ zoneLink: 'http://localhost:8000' })).toBe('http://localhost:8000');
        expect(zoneLinkOf({ zoneLink: 'javascript:alert(1)' })).toBeNull();
        expect(zoneLinkOf({ zoneLink: 'https://a b' })).toBeNull();
        expect(zoneLinkOf({ zoneLink: null })).toBeNull();
        expect(zoneLinkOf({})).toBeNull();
    });
});

describe('demoAccountsOf', () => {
    it('reads the accounts of the quick switch in the given order', () => {
        expect(
            demoAccountsOf({
                demoAccounts: [
                    { id: 2, name: 'Anna', email: 'anna@example.org' },
                    { id: 1, name: 'Ben', email: 'ben@example.org' },
                ],
            }),
        ).toEqual([
            { id: 2, name: 'Anna', email: 'anna@example.org' },
            { id: 1, name: 'Ben', email: 'ben@example.org' },
        ]);
    });

    it('is empty where the server sends no list, as in production', () => {
        expect(demoAccountsOf({})).toEqual([]);
        expect(demoAccountsOf({ demoAccounts: null })).toEqual([]);
        expect(demoAccountsOf({ demoAccounts: 'x' })).toEqual([]);
    });

    it('drops malformed entries', () => {
        expect(
            demoAccountsOf({
                demoAccounts: [{ id: 'x', name: 'A', email: 'a' }, { id: 1, name: '', email: 'b' }, null],
            }),
        ).toEqual([]);
    });
});

describe('userId', () => {
    it('reads auth.user.id', () => {
        expect(userId({ auth: { user: { id: 4 } } })).toBe(4);
        expect(userId({ auth: { user: null } })).toBeNull();
        expect(userId({})).toBeNull();
    });
});

describe('bundleEntriesOf', () => {
    it('keeps the server order, local paths and known icons', () => {
        expect(
            bundleEntriesOf({
                navigation: [
                    { href: '/tickets', label: 'Anfragen', icon: 'inbox' },
                    { href: '/catalog', label: 'Software-Katalog', icon: 'no-such-icon' },
                ],
            }),
        ).toEqual([
            { href: '/tickets', label: 'Anfragen', icon: 'inbox' },
            { href: '/catalog', label: 'Software-Katalog', icon: 'space' },
        ]);
    });

    it('drops malformed entries, foreign links and missing props', () => {
        expect(bundleEntriesOf({})).toEqual([]);
        expect(bundleEntriesOf({ navigation: 'x' })).toEqual([]);
        expect(
            bundleEntriesOf({
                navigation: [
                    null,
                    { href: 'https://example.org', label: 'a', icon: 'home' },
                    { href: '//example.org', label: 'b', icon: 'home' },
                    { href: '/x', label: '', icon: 'home' },
                    { href: 7, label: 'c', icon: 'home' },
                    { href: '/tostring', label: 'd', icon: 'toString' },
                ],
            }),
        ).toEqual([{ href: '/tostring', label: 'd', icon: 'space' }]);
    });
});
