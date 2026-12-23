import { type FormEvent, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, ActionLink, Alert, Select } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { percent, type Project as Loaded, projectPath } from './project';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';

// The project of a service draft (SLC-09.5 to SLC-09.8): from phase 2 on one space, whose work items show how far it
// is; and what the next decision point still needs, each with the role that delivers it.
export default function Project({ serviceId, phase }: { serviceId: number; phase: string }) {
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const path = projectPath(serviceId);

    useEffect(() => {
        let current = true;
        void command('GET', path)
            .then((answer) => {
                if (current) setLoaded(answer as Loaded);
            })
            .catch((failure: unknown) => {
                if (current) setError(failure instanceof CommandError ? failure.message : String(failure));
            });
        return () => {
            current = false;
        };
    }, [path, phase]);

    if (loaded === null) return error === null ? null : <Alert>{error}</Alert>;

    async function save(space: number | null) {
        setBusy(true);
        setError(null);
        try {
            setLoaded((await command('PUT', path, { space })) as Loaded);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    }

    const choose = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const value = new FormData(event.currentTarget).get('space');
        void save(Number(value));
    };

    const project = loaded.project;
    const share = project?.progress ? percent(project.progress) : null;

    return (
        <section aria-labelledby="service-project-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="service-project-title" className="mb-2 text-lg font-semibold">
                {t('services.project.title')}
            </h2>
            {project !== null ? (
                <div className="flex flex-wrap items-center gap-3">
                    <ActionLink
                        uiId={`services.project-space:${uiKey(String(project.space_id))}`}
                        label={t('services.project.space', { space: project.space })}
                        href={`/spaces/${project.space_id}`}
                        className="inline-block py-1 underline"
                    />
                    {project.progress === null ? (
                        <span className={muted}>{t('services.project.no_board')}</span>
                    ) : (
                        <span>
                            {share === null
                                ? t('services.project.no_items')
                                : t('services.project.progress', {
                                      done: String(project.progress.done),
                                      total: String(project.progress.total),
                                      share: String(share),
                                  })}
                        </span>
                    )}
                    {loaded.may_unlink && (
                        <ActionButton
                            uiId="services.project-unlink"
                            label={t('services.project.unlink', { space: project.space })}
                            disabledReason={busy ? t('ui.busy') : null}
                            onPress={() => void save(null)}
                            className="rounded-md border border-zinc-400 px-3 py-1"
                        />
                    )}
                </div>
            ) : (
                <div className="flex flex-wrap items-center gap-3">
                    <p className={muted}>{loaded.linked ? t('services.project.hidden') : t('services.project.none')}</p>
                    {loaded.may_unlink && (
                        <ActionButton
                            uiId="services.project-unlink-hidden"
                            label={t('services.project.unlink_hidden')}
                            disabledReason={busy ? t('ui.busy') : null}
                            onPress={() => void save(null)}
                            className="rounded-md border border-zinc-400 px-3 py-1"
                        />
                    )}
                </div>
            )}
            {error !== null && <Alert>{error}</Alert>}
            {loaded.may_link && !loaded.linked && loaded.choices.length > 0 && (
                <form onSubmit={choose} className="mt-3 flex flex-col gap-3">
                    <label className="block">
                        {t('services.project.choose')}
                        <Select
                            uiId="services.project-choice"
                            label={t('services.project.choose')}
                            labelled
                            name="space"
                            options={loaded.choices.map((choice) => ({ value: String(choice.id), label: choice.name }))}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="services.project-link"
                        label={t('services.project.link')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
            {loaded.next_point !== null && (
                <>
                    <h3 className="mt-4 font-semibold">
                        {t('services.project.needs', { point: String(loaded.next_point) })}
                    </h3>
                    {loaded.evidence_hidden && <p className={muted}>{t('services.project.evidence_hidden')}</p>}
                    {loaded.needs.length === 0 ? (
                        <p className={muted}>{t('services.project.complete')}</p>
                    ) : (
                        <ul
                            aria-label={t('services.project.needs', { point: String(loaded.next_point) })}
                            className="list-disc pl-6"
                        >
                            {loaded.needs.map((need) => (
                                <li key={`${need.kind}-${need.key}`}>
                                    {t('services.project.need', { item: need.label, role: need.role_label })}
                                </li>
                            ))}
                        </ul>
                    )}
                </>
            )}
        </section>
    );
}
