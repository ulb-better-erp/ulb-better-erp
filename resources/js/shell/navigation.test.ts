import { describe, expect, it } from 'vitest';

import { icons } from '../ui/Icon';
import { checkId } from '../ui/registry';
import { currentHref, navId, navigation } from './navigation';

describe('navigation', () => {
    it('has "Mir zugewiesen" as first entry (UX-03)', () => {
        expect(navigation[0]).toMatchObject({ href: '/assigned', label: 'shell.assigned' });
    });

    it('gives every entry an icon that exists (DS-NAV-02)', () => {
        for (const entry of navigation) expect(Object.keys(icons)).toContain(entry.icon);
    });

    it('has no duplicate targets', () => {
        const hrefs = navigation.map((entry) => entry.href);
        expect(new Set(hrefs).size).toBe(hrefs.length);
    });

    // A bundle entry with a second path segment (`/okr/roadmap`) once broke the shell on desktop: its ID was invalid.
    it('gives every possible entry path a valid UI ID', () => {
        for (const href of ['/', '/assigned', '/okr', '/okr/check-ins', '/a/b/c', '/service-metrics', '/ä ü?x=1']) {
            expect(() => checkId(navId(href))).not.toThrow();
        }
        expect(navId('/okr')).toBe('shell.nav:okr');
        expect(new Set(['/okr/roadmap', '/okr-roadmap', '/okr_roadmap'].map(navId)).size).toBe(3);
    });

    it('marks exactly the deepest entry a page lies in', () => {
        const hrefs = ['/', '/assigned', '/okr', '/okr/check-ins', '/okr/roadmap', '/okrs'];
        expect(currentHref('/okr', hrefs)).toBe('/okr');
        expect(currentHref('/okr/roadmap', hrefs)).toBe('/okr/roadmap');
        expect(currentHref('/okr/objectives/3', hrefs)).toBe('/okr');
        expect(currentHref('/okrs/1', hrefs)).toBe('/okrs');
        expect(currentHref('/', hrefs)).toBe('/');
        expect(currentHref('/tickets', hrefs)).toBeUndefined();
    });
});
