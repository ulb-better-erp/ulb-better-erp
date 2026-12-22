import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import { type LinkedPage, WikiPages } from '../pages/work-items/Show';

// CLS-02.14: every row of a work item's wiki pages shows the page's class.

function linked(id: number, cls: string): LinkedPage {
    return { id, title: `Seite ${id}`, url: `/wiki/spaces/1?page=${id}`, files: [], class: cls };
}

describe('work item wiki pages', () => {
    it('shows the class of every page', () => {
        const html = renderToStaticMarkup(<WikiPages pages={[linked(1, 'V1'), linked(2, 'V2')]} />);
        const rows = html.split('<li').slice(1);
        expect(rows).toHaveLength(2);
        expect(rows[0]).toContain('data-class="V1"');
        expect(rows[1]).toContain('data-class="V2"');
    });
});
