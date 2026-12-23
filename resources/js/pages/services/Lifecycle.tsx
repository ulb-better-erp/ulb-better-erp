import { type ReactNode } from 'react';

import { t } from '../../i18n';
import { type OverviewRow, overviewCount } from '../../services/lifecycle';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionLink } from '../../ui/controls';
import { uiKey } from '../../ui/registry';

const cell = 'border-b border-zinc-200 px-3 py-2 text-left dark:border-zinc-700';

// The lifecycle overview (SLC-01.4): every service the reader may read with its phase, its retirement status and the
// open changes, open problems and next review of the practices that are built; one that is not shows that it is not
// available yet, never 0.
export default function Lifecycle({ services }: { services: OverviewRow[] }) {
    return (
        <Page title={t('services.lifecycle.overview')}>
            {services.length === 0 ? (
                <p>{t('services.lifecycle.no_services')}</p>
            ) : (
                <table className="mt-4 border-collapse text-sm">
                    <caption className="sr-only">{t('services.lifecycle.overview')}</caption>
                    <thead>
                        <tr>
                            {(['service', 'phase_head', 'status', 'changes', 'problems', 'review'] as const).map(
                                (key) => (
                                    <th key={key} scope="col" className={cell}>
                                        {t(`services.lifecycle.columns.${key}`)}
                                    </th>
                                ),
                            )}
                        </tr>
                    </thead>
                    <tbody>
                        {services.map((service) => (
                            <tr key={service.id} data-service={service.service_id}>
                                <th scope="row" className={cell}>
                                    <ActionLink
                                        uiId={`services.lifecycle-open:${uiKey(String(service.id))}`}
                                        label={`${service.service_id} ${service.name}`}
                                        href={`/services/${service.id}`}
                                        className="inline-block py-1 underline"
                                    />
                                </th>
                                <td className={cell}>
                                    {t('services.lifecycle.phase_short', {
                                        number: String(service.phase_number),
                                        phase: service.phase_label,
                                    })}
                                </td>
                                <td className={cell}>{service.status}</td>
                                <td className={cell}>{overviewCount(service, 'changes')}</td>
                                <td className={cell}>{overviewCount(service, 'problems')}</td>
                                <td className={cell}>{overviewCount(service, 'reviews')}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            )}
        </Page>
    );
}

Lifecycle.layout = (page: ReactNode) => <Shell>{page}</Shell>;
