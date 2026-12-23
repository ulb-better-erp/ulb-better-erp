import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import AiHelp from './AiHelp';
import type { ClassView } from './ClassBadge';

// CLS-03.9: the artefact names the models that may help, or why none may: the artefact, its class and the highest
// clearance any model has; without a model, that none is connected.

const view = (ai: ClassView['ai']): ClassView => ({
    reference: 'REQ-7',
    class: 'V2',
    default_class: 'V2',
    service: null,
    proposal: null,
    ai,
});

describe('AiHelp', () => {
    it('names every model that may help', () => {
        const html = renderToStaticMarkup(
            <AiHelp view={view({ models: ['gross (llm-intern)', 'assistent'], highest: 'V2' })} />,
        );
        expect(html).toContain('KI darf hier helfen: gross (llm-intern), assistent');
    });

    it('says why none may help', () => {
        const html = renderToStaticMarkup(<AiHelp view={view({ models: [], highest: 'V1' })} />);
        expect(html).toContain('keine KI freigegeben: REQ-7 ist V2, die höchste Freigabe eines Modells ist V1');
        expect(renderToStaticMarkup(<AiHelp view={view({ models: [], highest: null })} />)).toContain(
            'keine KI freigegeben: REQ-7 ist V2, kein Modell angebunden',
        );
    });

    it('shows nothing without the field', () => {
        expect(renderToStaticMarkup(<AiHelp view={view(undefined)} />)).toBe('');
    });
});
