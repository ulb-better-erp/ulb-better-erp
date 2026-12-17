import { type FormEvent, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionAnchor, ActionButton, Alert, Field, Select } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { type Section, type PenpotLinks as Links, penpotLinksPath } from './types';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/** A text field of a submitted form; `''` for a missing one. */
function text(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
}

/** The images of the shown version, offered as previews: file ID and description. */
function previews(sections: Section[]): { value: string; label: string }[] {
    const seen = new Set<number>();
    const options = [{ value: '', label: t('requirements.penpot.noPreview') }];
    for (const section of sections) {
        for (const image of section.images) {
            if (seen.has(image.file_id)) continue;
            seen.add(image.file_id);
            options.push({ value: String(image.file_id), label: image.alt });
        }
    }
    return options;
}

// The Penpot designs a requirement links to (issue 79, ANF-10): title, link and preview; writers add and
// remove links. Penpot's content is never loaded: the link opens Penpot itself.
export default function PenpotLinks({ requirementId, sections }: { requirementId: number; sections: Section[] }) {
    const [links, setLinks] = useState<Links | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const path = penpotLinksPath(requirementId);

    useEffect(() => {
        let current = true;
        void command('GET', path)
            .then((loaded) => {
                if (current) setLinks(loaded as Links);
            })
            .catch((failure: unknown) => {
                if (current) setError(failure instanceof CommandError ? failure.message : String(failure));
            });
        return () => {
            current = false;
        };
    }, [path]);

    if (links === null) return error === null ? null : <Alert>{error}</Alert>;

    async function run(change: () => Promise<unknown>) {
        setBusy(true);
        setError(null);
        try {
            setLinks((await change()) as Links);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    }

    const add = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        const preview = text(data, 'preview');
        void run(() =>
            command('POST', path, {
                url: text(data, 'url'),
                title: text(data, 'title'),
                preview_file_id: preview === '' ? null : Number(preview),
            }),
        );
    };

    return (
        <section aria-labelledby="penpot-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="penpot-title" className="mb-2 text-lg font-semibold">
                {t('requirements.penpot.title')}
            </h2>
            {links.links.length === 0 ? (
                <p>{t('requirements.penpot.none')}</p>
            ) : (
                <ul aria-label={t('requirements.penpot.title')} className="flex flex-col gap-3">
                    {links.links.map((link) => (
                        <li key={link.id} className="flex flex-col gap-1">
                            <ActionAnchor
                                uiId={`requirements.penpot-open:${uiKey(String(link.id))}`}
                                label={t('requirements.penpot.open', { title: link.title })}
                                href={link.url}
                                rel="noopener noreferrer"
                                target="_blank"
                                className="inline-block py-1 font-semibold underline"
                            >
                                {t('requirements.penpot.open', { title: link.title })}
                            </ActionAnchor>
                            {link.preview_url !== null && (
                                <img
                                    src={link.preview_url}
                                    alt={t('requirements.penpot.preview', { title: link.title })}
                                    loading="lazy"
                                    className="max-w-full rounded-md border border-zinc-300 dark:border-zinc-700"
                                />
                            )}
                            {links.may_write && (
                                <ActionButton
                                    uiId={`requirements.penpot-remove:${uiKey(String(link.id))}`}
                                    label={t('requirements.penpot.remove', { title: link.title })}
                                    disabledReason={busy ? t('ui.busy') : null}
                                    onPress={() => void run(() => command('DELETE', `${path}/${link.id}`))}
                                    className="self-start rounded-md border border-zinc-400 px-3 py-1"
                                />
                            )}
                        </li>
                    ))}
                </ul>
            )}
            {error !== null && <Alert>{error}</Alert>}
            {links.may_write && (
                <form onSubmit={add} className="mt-3 flex flex-col gap-3">
                    <label className="block">
                        {t('requirements.penpot.url', { host: links.host })}
                        <Field
                            uiId="requirements.penpot-url"
                            label={t('requirements.penpot.url', { host: links.host })}
                            labelled
                            name="url"
                            required
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('requirements.penpot.linkTitle')}
                        <Field
                            uiId="requirements.penpot-title"
                            label={t('requirements.penpot.linkTitle')}
                            labelled
                            name="title"
                            required
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('requirements.penpot.previewField')}
                        <Select
                            uiId="requirements.penpot-preview"
                            label={t('requirements.penpot.previewField')}
                            labelled
                            name="preview"
                            options={previews(sections)}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="requirements.penpot-add"
                        label={t('requirements.penpot.add')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
        </section>
    );
}
