import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import ClassBadge from './ClassBadge';

// CLS-02.13/.14: the badge names the class for screen readers and colours it by role; an unknown class
// looks like V3, so a broken value never looks harmless.

describe('ClassBadge', () => {
    it.each([
        ['V1', 'zinc'],
        ['V2', 'sky'],
        ['V3', 'red'],
        ['V9', 'red'],
    ])('shows %s in the %s family', (value, family) => {
        const html = renderToStaticMarkup(<ClassBadge value={value} />);
        expect(html).toContain(`data-class="${value}"`);
        expect(html).toContain(`<span class="sr-only">Vertraulichkeitsklasse ${value}</span>`);
        expect(html).toContain(`<span aria-hidden="true">${value}</span>`);
        expect(html).toContain(`border-${family}-300`);
        for (const other of ['zinc', 'sky', 'red'].filter((name) => name !== family)) {
            expect(html).not.toContain(`border-${other}-300`);
        }
    });
});
