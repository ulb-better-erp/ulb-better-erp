import { router } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionAnchor, ActionButton, Field, FieldError } from '../ui/controls';
import { primaryAction } from '../ui/surfaces';
import { base64OfDataUrl } from '../work-items/detailMode';
import { size } from './size';

// Files attached to a work item or a wiki page (issues 22 and 36): the list with downloads and the form
// that attaches one through a command. The files themselves live in the space's file store.

export interface AttachedFile {
    id: number;
    name: string;
    size: number;
    url: string;
}

function readAsBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(base64OfDataUrl(typeof reader.result === 'string' ? reader.result : ''));
        reader.onerror = () => reject(reader.error ?? new Error('read'));
        reader.readAsDataURL(file);
    });
}

/** The files with their downloads; `label` names the list. */
export function FileList({
    files,
    label,
    uiIdOf,
}: {
    files: AttachedFile[];
    label: string;
    /** The UI ID of a file's download, such as `(file) => \`work-items.file:${file.id}\``. */
    uiIdOf: (file: AttachedFile) => string;
}) {
    if (files.length === 0) return <p className="text-sm text-zinc-700 dark:text-zinc-300">{t('workItems.noFiles')}</p>;
    return (
        <ul aria-label={label} className="flex flex-col gap-2 text-sm">
            {files.map((file) => (
                <li key={file.id}>
                    {/* A full page load: the download is a file, not a page. */}
                    <ActionAnchor
                        uiId={uiIdOf(file)}
                        label={t('files.download', { name: file.name })}
                        href={file.url}
                        className="inline-flex py-1 underline"
                    >
                        {file.name}
                    </ActionAnchor>{' '}
                    ({size(file.size)})
                </li>
            ))}
        </ul>
    );
}

interface AttachProps {
    /** The command that attaches: `POST` with `name` and `content` as base64. */
    path: string;
    /** The UI IDs of the file field, its error and the button. */
    uiIds: { file: string; error: string; attach: string };
    mayAttach: boolean;
    maxUpload: number;
    /** The props to reload once the file is attached. */
    reload: string[];
}

/** Attaches one file; greyed out with the reason without the right to upload. */
export function AttachForm({ path, uiIds, mayAttach, maxUpload, reload }: AttachProps) {
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const submit = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const form = event.currentTarget;
        const chosen = new FormData(form).get('file');
        if (!(chosen instanceof File) || chosen.name === '') {
            setError(t('workItems.attachChoose'));
            return;
        }
        setBusy(true);
        setError(null);
        try {
            await command('POST', path, { name: chosen.name, content: await readAsBase64(chosen) });
            form.reset();
            router.reload({ only: reload });
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        } finally {
            setBusy(false);
        }
    };
    const label = t('workItems.attach', { max: size(maxUpload) });
    return (
        <form onSubmit={(event) => void submit(event)} className="mt-4 flex flex-wrap items-end gap-2">
            <label className="block text-sm">
                {label}
                <Field
                    uiId={uiIds.file}
                    label={label}
                    labelled
                    error={error}
                    errorId={uiIds.error}
                    name="file"
                    type="file"
                    disabled={!mayAttach}
                    className="mt-1 block"
                />
            </label>
            <ActionButton
                uiId={uiIds.attach}
                label={busy ? t('ui.busy') : t('workItems.attachSubmit')}
                type="submit"
                disabledReason={mayAttach ? (busy ? t('ui.busy') : null) : t('workItems.noAttachRight')}
                className={`${primaryAction} px-4 py-2`}
            />
            <FieldError id={uiIds.error} error={error} className="w-full" />
        </form>
    );
}
