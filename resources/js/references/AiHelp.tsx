import { t } from '../i18n';
import type { ClassView } from './ClassBadge';

/**
 * Which AI may help with this artefact (CLS-03.9): every model cleared for its class, or why none is, with the
 * artefact, its class and the highest clearance any model has.
 */
export default function AiHelp({ view }: { view: ClassView }) {
    if (view.ai === undefined) return null;
    const { models, highest } = view.ai;
    const text =
        models.length > 0
            ? t('references.aiHelps', { models: models.join(', ') })
            : highest === null
              ? t('references.aiNoModel', { reference: view.reference, class: view.class })
              : t('references.aiNone', { reference: view.reference, class: view.class, highest });
    return (
        <p data-ai-help={models.length > 0} className="mb-2 text-sm text-zinc-700 dark:text-zinc-300">
            {text}
        </p>
    );
}
