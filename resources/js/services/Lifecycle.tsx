import { useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { Alert } from '../ui/controls';
import { sheet } from '../ui/surfaces';
import { accessText, type Lifecycle as Loaded, lifecyclePath, phaseLine, stateText } from './lifecycle';

const cell = 'border-b border-zinc-200 px-3 py-2 text-left dark:border-zinc-700';

// The lifecycle of a service (SLC-01): its engineering phase, and the eight operating practices with their FitSM
// process, what the phase offers and what each has to say. A practice's own content comes with that practice.
export default function Lifecycle({ serviceId, phase }: { serviceId: number; phase: string }) {
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [error, setError] = useState<string | null>(null);
    const path = lifecyclePath(serviceId);

    useEffect(() => {
        let current = true;
        void command('GET', path)
            .then((answer) => {
                if (!current) return;
                setLoaded(answer as Loaded);
                setError(null);
            })
            .catch((failure: unknown) => {
                if (current) setError(failure instanceof CommandError ? failure.message : String(failure));
            });
        return () => {
            current = false;
        };
    }, [path, phase]);

    if (loaded === null) return error === null ? null : <Alert>{error}</Alert>;
    const stale = error === null ? null : <Alert className="mb-2">{error}</Alert>;

    return (
        <section aria-labelledby="service-lifecycle-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="service-lifecycle-title" className="mb-2 text-lg font-semibold">
                {t('services.lifecycle.title')}
            </h2>
            {stale}
            <p data-lifecycle="phase">{phaseLine(loaded)}</p>
            <table className="mt-4 border-collapse text-sm">
                <caption className="sr-only">{t('services.lifecycle.title')}</caption>
                <thead>
                    <tr>
                        <th scope="col" className={cell}>
                            {t('services.lifecycle.practice')}
                        </th>
                        <th scope="col" className={cell}>
                            {t('services.lifecycle.fitsm')}
                        </th>
                        <th scope="col" className={cell}>
                            {t('services.lifecycle.access_head')}
                        </th>
                        <th scope="col" className={cell}>
                            {t('services.lifecycle.state')}
                        </th>
                    </tr>
                </thead>
                <tbody>
                    {loaded.practices.map((practice) => (
                        <tr key={practice.key} data-practice={practice.key} data-access={practice.access}>
                            <th scope="row" className={cell}>
                                {practice.label}
                            </th>
                            <td className={cell}>{practice.fitsm}</td>
                            <td className={cell}>{accessText(practice)}</td>
                            <td className={cell}>{stateText(practice, loaded)}</td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </section>
    );
}
