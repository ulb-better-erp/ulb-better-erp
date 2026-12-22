import { t } from '../i18n';

/** The class of an artefact as its page receives it (`references::classes::ClassView`). */
export interface ClassView {
    reference: string;
    class: string;
    default_class: string;
    service: string | null;
    /** What the personal data check proposes (CLS-02.8), while the class is below it. */
    proposal: { class: string; kinds: string[]; acceptable: boolean } | null;
    /** The models cleared for the class (CLS-03.9) and the highest clearance of any model, `null` without one; absent
     * only in a page's own fixtures. */
    ai?: { models: string[]; highest: string | null };
}

const looks: Record<string, string> = {
    V1: 'border-zinc-300 bg-zinc-100 text-zinc-700 dark:border-zinc-600 dark:bg-zinc-800 dark:text-zinc-300',
    V2: 'border-sky-300 bg-sky-100 text-sky-900 dark:border-sky-700 dark:bg-sky-950 dark:text-sky-100',
    V3: 'border-red-300 bg-red-50 text-red-800 dark:border-red-700 dark:bg-red-950 dark:text-red-300',
};

/** The confidentiality class of one artefact as a small label (CLS-02.13, CLS-02.14); an unknown class looks like V3. */
export default function ClassBadge({ value }: { value: string }) {
    return (
        <span
            data-class={value}
            title={t('references.class', { class: value })}
            className={`inline-flex items-center rounded-md border px-1.5 font-mono text-xs ${looks[value] ?? looks.V3}`}
        >
            <span className="sr-only">{t('references.class', { class: value })}</span>
            <span aria-hidden="true">{value}</span>
        </span>
    );
}
