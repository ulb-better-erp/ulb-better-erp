import { t } from '../i18n';
import { ActionLink } from '../ui/controls';
import AccessibilityLink, { ACCESSIBILITY_PATH } from './AccessibilityLink';

export const PRIVACY_PATH = '/datenschutz';
export const IMPRINT_PATH = '/impressum';

const LINK = 'block rounded-md px-3 py-2 text-sm underline hover:bg-zinc-200 dark:hover:bg-zinc-800';

/**
 * "Barrierefreiheit", "Datenschutz" and "Impressum" at the same place on every page (WCAG 3.2.6, DS-LAY-05,
 * #240, #271): in the shell and on pages without it, reachable signed out.
 */
export default function LegalLinks({ path = '' }: { path?: string }) {
    return (
        <>
            <AccessibilityLink current={path === ACCESSIBILITY_PATH} />
            <ActionLink
                uiId="shell.privacy"
                label={t('shell.privacy')}
                href={PRIVACY_PATH}
                aria-current={path === PRIVACY_PATH ? 'page' : undefined}
                className={`${LINK} ${path === PRIVACY_PATH ? 'font-semibold' : ''}`}
            />
            <ActionLink
                uiId="shell.imprint"
                label={t('shell.imprint')}
                href={IMPRINT_PATH}
                aria-current={path === IMPRINT_PATH ? 'page' : undefined}
                className={`${LINK} ${path === IMPRINT_PATH ? 'font-semibold' : ''}`}
            />
        </>
    );
}
