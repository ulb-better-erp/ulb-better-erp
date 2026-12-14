import { Form, Head, usePage } from '@inertiajs/react';

import { t } from '../../i18n';
import { DemoAccountList } from '../../shell/DemoSwitch';
import { demoAccountsOf } from '../../shell/props';
import ZoneBand from '../../shell/ZoneBand';
import LegalLinks from '../../shell/LegalLinks';
import { ActionAnchor, ActionButton, Field, FieldError } from '../../ui/controls';
import { primaryAction, sheet } from '../../ui/surfaces';

interface Props {
    localAccounts: boolean;
    oidc: boolean;
    status?: string | null;
}

export default function Login({ localAccounts, oidc, status }: Props) {
    const demoAccounts = demoAccountsOf(usePage().props);
    return (
        <>
            <Head title={t('login.title')} />
            <ZoneBand />
            <div className="flex min-h-screen items-center justify-center px-6">
                <main className={`w-full max-w-sm space-y-6 ${sheet}`}>
                    <h1 className="text-2xl font-semibold">{t('login.title')}</h1>

                    {status && (
                        <p
                            role="status"
                            className="rounded border border-amber-300 bg-amber-50 p-3 text-sm dark:border-amber-700 dark:bg-amber-950"
                        >
                            {status}
                        </p>
                    )}

                    {demoAccounts.length > 0 && (
                        <section className="space-y-2 rounded-md border border-zinc-300 p-3 dark:border-zinc-600">
                            <h2 className="text-sm font-medium">{t('demo.quickTitle')}</h2>
                            <DemoAccountList accounts={demoAccounts} current={null} />
                        </section>
                    )}

                    {oidc && (
                        // A full page load: the identity provider is another site.
                        <ActionAnchor
                            uiId="login.oidc"
                            label={t('login.oidc')}
                            href="/auth/oidc/redirect"
                            className={`${primaryAction} block text-center px-4 py-2`}
                        >
                            {t('login.oidc')}
                        </ActionAnchor>
                    )}

                    {oidc && localAccounts && (
                        <p className="text-center text-sm text-zinc-600 dark:text-zinc-400">{t('login.or')}</p>
                    )}

                    {localAccounts && (
                        <Form action="/login" method="post" className="space-y-4" resetOnError={['password']}>
                            {({ errors, processing }) => (
                                <>
                                    <label className="block text-sm">
                                        {t('login.email')}
                                        <Field
                                            uiId="login.email"
                                            label={t('login.email')}
                                            labelled
                                            error={errors.email ?? null}
                                            errorId="login-error"
                                            name="email"
                                            type="email"
                                            autoComplete="username"
                                            required
                                            className="mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900"
                                        />
                                    </label>
                                    <label className="block text-sm">
                                        {t('login.password')}
                                        <Field
                                            uiId="login.password"
                                            label={t('login.password')}
                                            labelled
                                            error={errors.password ?? null}
                                            errorId="login-error"
                                            name="password"
                                            type="password"
                                            autoComplete="current-password"
                                            required
                                            className="mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900"
                                        />
                                    </label>
                                    <FieldError id="login-error" error={errors.email ?? errors.password} />
                                    <ActionButton
                                        uiId="login.submit"
                                        label={t('login.submit')}
                                        type="submit"
                                        disabledReason={processing ? t('ui.busy') : null}
                                        className={`${primaryAction} w-full px-4 py-2`}
                                    />
                                </>
                            )}
                        </Form>
                    )}

                    {!oidc && !localAccounts && <p className="text-sm">{t('login.none')}</p>}
                    <LegalLinks />
                </main>
            </div>
        </>
    );
}
