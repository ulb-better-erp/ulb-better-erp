import { describe, expect, it } from 'vitest';

import { fieldOf, linksPath, pageFilesPath, pagesPath, wikiPath } from './paths';

describe('wiki paths', () => {
    it('names the page and the commands of a space', () => {
        expect(wikiPath(3)).toBe('/wiki/spaces/3');
        expect(wikiPath(3, 7)).toBe('/wiki/spaces/3?page=7');
        expect(pagesPath(3)).toBe('/api/spaces/3/wiki');
        expect(pagesPath(3, 7)).toBe('/api/spaces/3/wiki/7');
    });

    it('names the links and files of a page (issue 36)', () => {
        expect(linksPath(3, 7)).toBe('/api/spaces/3/wiki/7/links');
        expect(linksPath(3, 7, 12)).toBe('/api/spaces/3/wiki/7/links/12');
        expect(pageFilesPath(3, 7)).toBe('/api/spaces/3/wiki/7/files');
    });

    it('reads form fields as text', () => {
        const form = new FormData();
        form.set('title', ' Start ');
        expect(fieldOf(form, 'title')).toBe(' Start ');
        expect(fieldOf(form, 'missing')).toBe('');
    });
});
