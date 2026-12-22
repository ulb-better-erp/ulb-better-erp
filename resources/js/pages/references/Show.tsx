import { useForm } from '@inertiajs/react';
import type { FormEvent, ReactNode } from 'react';

import { t } from '../../i18n';
import Badge from '../../references/Badge';
import { type BadgeInfo, badgeStore } from '../../references/badges';
import ClassBadge from '../../references/ClassBadge';
import RefText from '../../references/RefText';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Field, FieldError } from '../../ui/controls';
import Icon from '../../ui/Icon';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    badge: BadgeInfo;
    links: { other: BadgeInfo }[];
    /** Whether this account may flag the artifact as possibly V4 (a unit: only from inside or above). */
    flaggable: boolean;
}

/** One artifact with its links on both sides (WI-03); the full page of types without their own. */
export default function Show({ badge, links, flaggable }: Props) {
    badgeStore.seed([badge, ...links.map((link) => link.other)]);
    const form = useForm({ to: '' });
    const submit = (event: FormEvent) => {
        event.preventDefault();
        form.post(`/references/${badge.id}/links`, { preserveScroll: true, onSuccess: () => form.reset() });
    };
    return (
        <Page title={`${badge.id} ${badge.title}`} v4Reference={flaggable ? badge.id : undefined}>
            <p className="text-sm text-zinc-600 dark:text-zinc-400">
                {badge.kind} · {t('references.class', { class: badge.class })}
            </p>
            <p className="mt-2">
                <RefText text={badge.summary} />
            </p>
            <h2 className="mt-6 mb-2 text-lg font-semibold">{t('references.links')}</h2>
            {links.length === 0 ? (
                <p className="text-zinc-700 dark:text-zinc-300">{t('references.noLinks')}</p>
            ) : (
                <ul aria-label={t('references.links')} className="flex flex-col gap-2">
                    {links.map(({ other }) => (
                        <li key={other.id} className="flex flex-wrap items-center gap-2">
                            <Badge badge={other} />
                            <ClassBadge value={other.class} />
                            <span>{other.title}</span>
                            <ActionLink
                                uiId={`references.unlink:${other.id}`}
                                label={t('references.unlink', { ref: other.id })}
                                href={`/references/${badge.id}/links/${other.id}`}
                                method="delete"
                                preserveScroll
                                className="ml-auto flex items-center rounded-md p-2 hover:bg-zinc-200 dark:hover:bg-zinc-800"
                            >
                                <Icon name="remove" />
                            </ActionLink>
                        </li>
                    ))}
                </ul>
            )}
            <form onSubmit={submit} className="mt-4 flex flex-wrap items-end gap-2">
                <label className="flex flex-col gap-1">
                    <span className="text-sm">{t('references.linkTo')}</span>
                    <Field
                        uiId="references.link-to"
                        label={t('references.linkTo')}
                        labelled
                        error={form.errors.to ?? null}
                        errorId="link-error"
                        name="to"
                        value={form.data.to}
                        onChange={(event) => form.setData('to', event.target.value)}
                        maxLength={22}
                        className="rounded-md border border-zinc-300 bg-white px-2 py-1 font-mono dark:border-zinc-700 dark:bg-zinc-900"
                    />
                </label>
                <ActionButton
                    uiId="references.link"
                    label={t('references.link')}
                    type="submit"
                    disabledReason={form.processing ? t('ui.busy') : null}
                    className={`${primaryAction} px-3 py-1.5`}
                />
                <FieldError id="link-error" error={form.errors.to} className="w-full" />
            </form>
        </Page>
    );
}

Show.layout = (page: ReactNode) => <Shell>{page}</Shell>;
