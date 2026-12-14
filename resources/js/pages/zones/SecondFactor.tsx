import { Form, Head } from '@inertiajs/react';

import { t } from '../../i18n';
import ZoneBand from '../../shell/ZoneBand';
import LegalLinks from '../../shell/LegalLinks';
import { ActionButton, ActionLink, Field, FieldError } from '../../ui/controls';
import { primaryAction, sheet } from '../../ui/surfaces';

interface Props {
    /** Holds the key zones.v3.enter (issue 158); without it only sign-out is offered. */
    admitted: boolean;
    enrolled: boolean;
}

/** The second factor of zone V3, once per session (issue 16, okf/architecture/zones.md). */
export default function SecondFactor({ admitted, enrolled }: Props) {
    return (
        <>
            <Head title={t('secondFactor.title')} />
            <ZoneBand />
            <div className="flex min-h-screen items-center justify-center px-6">
                <main className={`w-full max-w-sm space-y-6 ${sheet}`}>
                    <h1 className="text-2xl font-semibold">{t('secondFactor.title')}</h1>
                    {!admitted ? (
                        <p
                            role="status"
                            className="rounded border border-amber-300 bg-amber-50 p-3 text-sm dark:border-amber-700 dark:bg-amber-950"
                        >
                            {t('secondFactor.notAdmitted')}
                        </p>
                    ) : enrolled ? (
                        <>
                            <p className="text-sm">{t('secondFactor.intro')}</p>
                            <Form action="/zone/second-factor" method="post" className="space-y-4" resetOnError>
                                {({ errors, processing }) => (
                                    <>
                                        <label className="block text-sm">
                                            {t('secondFactor.code')}
                                            <Field
                                                uiId="second-factor.code"
                                                label={t('secondFactor.code')}
                                                labelled
                                                error={errors.code ?? null}
                                                errorId="second-factor-error"
                                                name="code"
                                                inputMode="numeric"
                                                autoComplete="one-time-code"
                                                pattern="[0-9 ]{6,7}"
                                                maxLength={7}
                                                required
                                                autoFocus
                                                className="mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900 tracking-widest"
                                            />
                                        </label>
                                        <FieldError id="second-factor-error" error={errors.code} />
                                        <ActionButton
                                            uiId="second-factor.submit"
                                            label={t('secondFactor.submit')}
                                            type="submit"
                                            disabledReason={processing ? t('ui.busy') : null}
                                            className={`${primaryAction} w-full px-4 py-2`}
                                        />
                                    </>
                                )}
                            </Form>
                        </>
                    ) : (
                        <p
                            role="status"
                            className="rounded border border-amber-300 bg-amber-50 p-3 text-sm dark:border-amber-700 dark:bg-amber-950"
                        >
                            {t('secondFactor.notEnrolled')}
                        </p>
                    )}
                    <ActionLink
                        uiId="second-factor.logout"
                        label={t('secondFactor.logout')}
                        href="/logout"
                        method="post"
                        className="text-sm underline"
                    />
                    <LegalLinks />
                </main>
            </div>
        </>
    );
}
