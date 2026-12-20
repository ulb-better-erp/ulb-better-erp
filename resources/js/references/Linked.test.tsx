import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import type { BadgeInfo } from './badges';
import Linked from './Linked';

// CLS-02.14: every row of a list of linked entries shows the entry's class.

function info(id: string, cls: string): BadgeInfo {
    return { id, kind: 'Anforderung', title: `Titel ${id}`, summary: '', url: `/x/${id}`, class: cls };
}

describe('Linked', () => {
    it('shows the class of every linked entry', () => {
        const html = renderToStaticMarkup(
            <Linked artifact="WI-1" linked={[{ other: info('REQ-1', 'V1') }, { other: info('TK-2', 'V3') }]} />,
        );
        const rows = html.split('<li').slice(1);
        expect(rows).toHaveLength(2);
        expect(rows[0]).toContain('data-class="V1"');
        expect(rows[1]).toContain('data-class="V3"');
    });
});
