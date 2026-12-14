import { Head } from '@inertiajs/react';

import { t, type TextKey } from '../i18n';
import ZoneBand from '../shell/ZoneBand';
import LegalLinks from '../shell/LegalLinks';
import { ActionAnchor } from '../ui/controls';
import { primaryAction, sheet } from '../ui/surfaces';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

/** German text per status (UX-06); the framework's own message is English and stays out (DS-TXT-01). */
const byStatus: Record<number, TextKey> = {
    403: 'error.forbidden',
    404: 'error.notFound',
    419: 'error.expired',
    429: 'error.tooMany',
    503: 'error.unavailable',
};

export function errorText(status: number): TextKey {
    return byStatus[status] ?? 'error.other';
}

export default function Error({ error }: Props) {
    const title = t('error.title', { status: String(error.status) });
    return (
        <>
            <Head title={title} />
            <ZoneBand />
            <div className="flex min-h-screen items-center justify-center px-6">
                <main className={`w-full max-w-sm space-y-4 ${sheet}`}>
                    <h1 className="text-2xl font-semibold">{title}</h1>
                    <p className="text-zinc-700 dark:text-zinc-300">{t(errorText(error.status))}</p>
                    {/* A full page load: the error page has no shell and no client state worth keeping. */}
                    <ActionAnchor
                        uiId="error.home"
                        label={t('error.home')}
                        href="/"
                        className={`${primaryAction} inline-block px-4 py-2`}
                    />
                    <LegalLinks />
                </main>
            </div>
        </>
    );
}
