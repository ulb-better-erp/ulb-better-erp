import { router } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useState } from 'react';

import { command, CommandError } from '../../http/command';
import { t } from '../../i18n';
import type { Detail, Limits, SpaceRef, Summary } from '../../requirements/types';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Field, FieldError, Select, TextArea } from '../../ui/controls';
import { uiKey } from '../../ui/registry';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    requirements: Summary[];
    /** The spaces the viewer may write requirements in. */
    spaces: SpaceRef[];
    limits: Limits;
}

const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** A text field of a submitted form; `''` for a missing one or a file. */
function text(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
}

function CreateForm({ spaces, limits }: { spaces: SpaceRef[]; limits: Limits }) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const submit = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        setBusy(true);
        setError(null);
        try {
            const created = (await command('POST', `/api/spaces/${text(data, 'space')}/requirements`, {
                title: text(data, 'title'),
                sections: [{ key: '1', heading: t('requirements.goal'), text: text(data, 'goal') }],
            })) as Detail;
            router.visit(`/requirements/${created.id}`);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
            setBusy(false);
        }
    };
    return (
        <form onSubmit={(event) => void submit(event)} className="mb-6 flex max-w-2xl flex-col gap-3">
            <h2 className="text-lg font-semibold">{t('requirements.create')}</h2>
            <label className="block text-sm">
                {t('requirements.space')}
                <Select
                    uiId="requirements.space"
                    label={t('requirements.space')}
                    labelled
                    name="space"
                    options={spaces.map((space) => ({ value: String(space.id), label: space.name }))}
                    className={field}
                />
            </label>
            <label className="block text-sm">
                {t('requirements.titleField')}
                <Field
                    uiId="requirements.title"
                    label={t('requirements.titleField')}
                    labelled
                    name="title"
                    required
                    maxLength={limits.title}
                    error={error}
                    errorId="requirements-create-error"
                    className={field}
                />
            </label>
            <label className="block text-sm">
                {t('requirements.goal')}
                <TextArea
                    uiId="requirements.goal"
                    label={t('requirements.goal')}
                    labelled
                    name="goal"
                    required
                    rows={3}
                    maxLength={limits.text}
                    className={field}
                />
            </label>
            <FieldError id="requirements-create-error" error={error} />
            <div>
                <ActionButton
                    uiId="requirements.create"
                    label={t('requirements.createSubmit')}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={`${primaryAction} px-4 py-2`}
                />
            </div>
        </form>
    );
}

// The requirements of every space the viewer sees (issue 72, ANF-01): title, space, newest and released
// version; a form for a new one in the spaces where the viewer may write.
export default function Index({ requirements, spaces, limits }: Props) {
    return (
        <Page title={t('requirements.title')}>
            <p className="mb-4 max-w-2xl">{t('requirements.intro')}</p>
            {spaces.length > 0 && <CreateForm spaces={spaces} limits={limits} />}
            <h2 className="mb-2 text-lg font-semibold">{t('requirements.list')}</h2>
            {requirements.length === 0 ? (
                <p>{t('requirements.empty')}</p>
            ) : (
                <ul aria-label={t('requirements.list')} className="flex flex-col gap-2">
                    {requirements.map((requirement) => (
                        <li
                            key={requirement.id}
                            className="flex flex-wrap items-center gap-3 rounded-md border border-zinc-300 p-3 dark:border-zinc-700"
                        >
                            <span className="rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700">
                                {requirement.ref}
                            </span>
                            <ActionLink
                                uiId={`requirements.open:${uiKey(requirement.ref)}`}
                                label={t('requirements.open', { ref: requirement.ref, title: requirement.title })}
                                href={requirement.url}
                                className="inline-block py-1 font-semibold underline"
                            >
                                {requirement.title}
                            </ActionLink>
                            <span className={muted}>
                                {t('requirements.inSpace', { space: requirement.space.name })}
                            </span>
                            <span className={muted}>
                                {t('requirements.version', { version: String(requirement.current_version) })}
                            </span>
                            <span className={muted}>
                                {requirement.released_version === null
                                    ? t('requirements.notReleased')
                                    : t('requirements.released', { version: String(requirement.released_version) })}
                            </span>
                        </li>
                    ))}
                </ul>
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
