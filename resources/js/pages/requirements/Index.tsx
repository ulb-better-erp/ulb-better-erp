import { router } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useState } from 'react';

import { command, CommandError } from '../../http/command';
import { t } from '../../i18n';
import {
    type Detail,
    type Intake,
    intakePath,
    type Limits,
    type ManagedSpace,
    type SpaceRef,
    submitPath,
    type Summary,
} from '../../requirements/types';
import ClassBadge from '../../references/ClassBadge';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert, Field, FieldError, Select, TextArea } from '../../ui/controls';
import { uiKey } from '../../ui/registry';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    requirements: Summary[];
    /** The spaces the viewer may write requirements in. */
    writableSpaces: SpaceRef[];
    /** The open intakes anyone may submit to (issue 74). */
    intakes: Intake[];
    /** The spaces the viewer manages, with their intakes. */
    managed: ManagedSpace[];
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

/** Where a new requirement goes: a space the viewer writes in, or an intake (issue 74). */
interface Target {
    kind: 'create' | 'submit';
    options: { value: string; label: string }[];
    path: (target: string) => string;
}

const ids = {
    create: {
        heading: 'requirements.create',
        target: 'requirements.space',
        title: 'requirements.title',
        goal: 'requirements.goal',
        submit: 'requirements.create',
        error: 'requirements-create-error',
    },
    submit: {
        heading: 'requirements.submitTitle',
        target: 'requirements.intake',
        title: 'requirements.submit-title',
        goal: 'requirements.submit-goal',
        submit: 'requirements.submit',
        error: 'requirements-submit-error',
    },
} as const;

function RequirementForm({ target, limits }: { target: Target; limits: Limits }) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const id = ids[target.kind];
    const creating = target.kind === 'create';
    const submit = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        setBusy(true);
        setError(null);
        try {
            const created = (await command('POST', target.path(text(data, 'target')), {
                title: text(data, 'title'),
                sections: [{ key: '1', heading: t('requirements.goal'), text: text(data, 'goal') }],
            })) as Detail;
            router.visit(`/requirements/${created.id}`);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
            setBusy(false);
        }
    };
    const targetLabel = creating ? t('requirements.space') : t('requirements.intake');
    return (
        <form onSubmit={(event) => void submit(event)} className="mb-6 flex max-w-2xl flex-col gap-3">
            <h2 className="text-lg font-semibold">{t(id.heading)}</h2>
            {!creating && <p className={muted}>{t('requirements.submitIntro')}</p>}
            <label className="block text-sm">
                {targetLabel}
                <Select
                    uiId={id.target}
                    label={targetLabel}
                    labelled
                    name="target"
                    options={target.options}
                    className={field}
                />
            </label>
            <label className="block text-sm">
                {t('requirements.titleField')}
                <Field
                    uiId={id.title}
                    label={t('requirements.titleField')}
                    labelled
                    name="title"
                    required
                    maxLength={limits.title}
                    error={error}
                    errorId={id.error}
                    className={field}
                />
            </label>
            <label className="block text-sm">
                {t('requirements.goal')}
                <TextArea
                    uiId={id.goal}
                    label={t('requirements.goal')}
                    labelled
                    name="goal"
                    required
                    rows={3}
                    maxLength={limits.text}
                    className={field}
                />
            </label>
            <FieldError id={id.error} error={error} />
            <div>
                <ActionButton
                    uiId={id.submit}
                    label={creating ? t('requirements.createSubmit') : t('requirements.submitSubmit')}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={`${primaryAction} px-4 py-2`}
                />
            </div>
        </form>
    );
}

function intakeState(intake: Intake | null): string {
    if (intake === null) return t('requirements.intakeNone');
    return intake.open
        ? t('requirements.intakeIsOpen', { name: intake.name })
        : t('requirements.intakeClosed', { name: intake.name });
}

/** The intake settings of one space the viewer manages (issue 74). */
function IntakeForm({ space, limits }: { space: ManagedSpace; limits: Limits }) {
    const [open, setOpen] = useState(space.intake?.open ?? false);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const key = uiKey(String(space.id));
    const save = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        setBusy(true);
        setError(null);
        try {
            // The name wraps in a text area so a long one stays readable on a phone; it is one line.
            const name = text(data, 'name').replace(/\s+/g, ' ');
            await command('PUT', intakePath(space.id), { name, open });
            router.reload();
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    };
    return (
        <li className="rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
            <h3 className="font-semibold">{t('requirements.intakeOf', { space: space.name })}</h3>
            <p className={`${muted} mb-2`}>{intakeState(space.intake)}</p>
            <form onSubmit={(event) => void save(event)} className="flex max-w-md flex-col gap-3">
                <label className="block text-sm">
                    {t('requirements.intakeName', { space: space.name })}
                    <TextArea
                        uiId={`requirements.intake-name:${key}`}
                        label={t('requirements.intakeName', { space: space.name })}
                        labelled
                        name="name"
                        rows={2}
                        defaultValue={space.intake?.name ?? space.name}
                        maxLength={limits.intake_name}
                        required
                        className={field}
                    />
                </label>
                <ActionButton
                    uiId={`requirements.intake-open:${key}`}
                    label={t('requirements.intakeOpen', { space: space.name })}
                    checked={open}
                    onPress={() => setOpen(!open)}
                    className="self-start rounded-md border border-zinc-400 px-3 py-1 aria-checked:bg-sky-100 dark:aria-checked:bg-sky-900"
                />
                {error !== null && <Alert>{error}</Alert>}
                <ActionButton
                    uiId={`requirements.intake-save:${key}`}
                    label={t('requirements.intakeSave', { space: space.name })}
                    type="submit"
                    disabledReason={busy ? t('ui.busy') : null}
                    className={`${primaryAction} self-start px-4 py-2`}
                />
            </form>
        </li>
    );
}

// The requirements of every space the viewer sees (issue 72, ANF-01): title, space, newest and released
// version; a form for a new one in the spaces where the viewer may write; a form to submit one through an open
// intake (issue 74, ANF-11); the intake settings of the spaces the viewer manages.
export default function Index({ requirements, writableSpaces: spaces, intakes, managed, limits }: Props) {
    return (
        <Page title={t('requirements.title')}>
            <p className="mb-4 max-w-2xl">{t('requirements.intro')}</p>
            {spaces.length > 0 && (
                <RequirementForm
                    target={{
                        kind: 'create',
                        options: spaces.map((space) => ({ value: String(space.id), label: space.name })),
                        path: (space) => `/api/spaces/${space}/requirements`,
                    }}
                    limits={limits}
                />
            )}
            {intakes.length > 0 && (
                <RequirementForm
                    target={{
                        kind: 'submit',
                        options: intakes.map((intake) => ({ value: String(intake.id), label: intake.name })),
                        path: submitPath,
                    }}
                    limits={limits}
                />
            )}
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
                            <ClassBadge value={requirement.class} />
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
            {managed.length > 0 && (
                <section aria-labelledby="requirements-intakes" className="mt-6">
                    <h2 id="requirements-intakes" className="mb-2 text-lg font-semibold">
                        {t('requirements.intakes')}
                    </h2>
                    <ul className="flex flex-col gap-3">
                        {managed.map((space) => (
                            <IntakeForm key={space.id} space={space} limits={limits} />
                        ))}
                    </ul>
                </section>
            )}
        </Page>
    );
}

Index.layout = (page: ReactNode) => <Shell>{page}</Shell>;
