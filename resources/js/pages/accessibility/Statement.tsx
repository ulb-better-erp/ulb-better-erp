import { Head } from '@inertiajs/react';

import { de } from '../../i18n/de';
import { t, type TextKey } from '../../i18n';
import { ACCESSIBILITY_PATH } from '../../shell/AccessibilityLink';
import LegalLinks from '../../shell/LegalLinks';
import ZoneBand from '../../shell/ZoneBand';
import { ActionAnchor, ActionLink } from '../../ui/controls';
import { primaryAction, sheet } from '../../ui/surfaces';

const OMBUDSMAN = 'https://www.mags.nrw/ombudsstelle-barrierefreie-informationstechnik';

/** The statement on accessibility (#240, BITV NRW): status, gaps from okf/design/wcag.md, feedback, enforcement. */
export default function Statement() {
    const gaps = Object.keys(de.accessibility.gaps) as (keyof typeof de.accessibility.gaps)[];
    return (
        <>
            <Head title={t('accessibility.title')} />
            <ZoneBand />
            <div className="flex min-h-screen justify-center px-6 py-10">
                <main className={`w-full max-w-2xl space-y-6 ${sheet}`}>
                    <h1 className="text-2xl font-semibold">{t('accessibility.title')}</h1>
                    <p>{t('accessibility.intro')}</p>

                    <section className="space-y-2">
                        <h2 className="text-lg font-semibold">{t('accessibility.statusHeading')}</h2>
                        <p>{t('accessibility.status')}</p>
                    </section>

                    <section className="space-y-2">
                        <h2 className="text-lg font-semibold">{t('accessibility.gapsHeading')}</h2>
                        <p>{t('accessibility.gapsIntro')}</p>
                        <ul aria-label={t('accessibility.gapsHeading')} className="list-disc space-y-2 pl-6">
                            {gaps.map((gap) => (
                                <li key={gap}>
                                    <span className="font-semibold">
                                        {t(`accessibility.gaps.${gap}.title` as TextKey)}
                                    </span>
                                    {' – '}
                                    {t(`accessibility.gaps.${gap}.note` as TextKey)}
                                </li>
                            ))}
                        </ul>
                    </section>

                    <section className="space-y-2">
                        <h2 className="text-lg font-semibold">{t('accessibility.feedbackHeading')}</h2>
                        <p>{t('accessibility.feedback')}</p>
                    </section>

                    <section className="space-y-2">
                        <h2 className="text-lg font-semibold">{t('accessibility.enforcementHeading')}</h2>
                        <p>{t('accessibility.enforcement')}</p>
                        {/* Another site: a full page load. */}
                        <ActionAnchor
                            uiId="accessibility.ombudsman"
                            label={t('accessibility.ombudsman')}
                            href={OMBUDSMAN}
                            className="inline-block rounded-md px-1 py-2 text-sky-800 underline dark:text-sky-300"
                        />
                    </section>

                    <p className="text-sm text-zinc-600 dark:text-zinc-400">{t('accessibility.created')}</p>
                    <ActionLink
                        uiId="accessibility.home"
                        label={t('accessibility.home')}
                        href="/"
                        className={`${primaryAction} inline-block px-4 py-2`}
                    />
                    <LegalLinks path={ACCESSIBILITY_PATH} />
                </main>
            </div>
        </>
    );
}
