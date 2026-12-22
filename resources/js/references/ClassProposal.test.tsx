import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import type { ClassView } from './ClassBadge';
import ClassProposal, { kindsText } from './ClassProposal';

// CLS-02.8: the page names the proposed class and the kinds found, never a value; who may decide gets
// accept (only where the class is admitted) and dismiss; nothing shows without a proposal.

const view = (proposal: ClassView['proposal']): ClassView => ({
    reference: 'REQ-7',
    class: 'V2',
    default_class: 'V2',
    service: null,
    proposal,
});

describe('ClassProposal', () => {
    it('shows nothing without a proposal', () => {
        expect(renderToStaticMarkup(<ClassProposal view={view(null)} canDecide />)).toBe('');
    });

    it('names the class and the kinds and offers both decisions where the class is admitted', () => {
        const html = renderToStaticMarkup(
            <ClassProposal view={view({ class: 'V3', kinds: ['mail', 'name'], acceptable: true })} canDecide />,
        );
        expect(html).toContain('data-proposal="V3"');
        expect(html).toContain('Vorschlag V3: Der Text enthält personenbezogene Daten (E-Mail-Adresse, Name).');
        expect(html).toContain('Als V3 einstufen');
        expect(html).toContain('Vorschlag verwerfen');
        expect(html).not.toContain('nicht zulässig');
    });

    it('asks to remove the data where the class is not admitted, and offers no accept', () => {
        const html = renderToStaticMarkup(
            <ClassProposal view={view({ class: 'V3', kinds: ['iban'], acceptable: false })} canDecide />,
        );
        expect(html).toContain('Hier ist V3 nicht zulässig');
        expect(html).not.toContain('Als V3 einstufen');
        expect(html).toContain('Vorschlag verwerfen');
    });

    it('offers no decision to who may not decide', () => {
        const html = renderToStaticMarkup(
            <ClassProposal view={view({ class: 'V3', kinds: ['mail'], acceptable: true })} canDecide={false} />,
        );
        expect(html).toContain('E-Mail-Adresse');
        expect(html).not.toContain('Vorschlag verwerfen');
        expect(html).not.toContain('Als V3 einstufen');
    });

    it('names every kind the server sends, an unknown one by its key', () => {
        expect(kindsText(['birth_date', 'iban', 'mail', 'matriculation', 'name', 'other'])).toBe(
            'Geburtsdatum, IBAN, E-Mail-Adresse, Matrikelnummer, Name, other',
        );
    });
});
