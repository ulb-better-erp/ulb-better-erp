import { router } from '@inertiajs/react';
import { type ChangeEvent, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionButton, Field, FieldError, Select, TextArea } from '../ui/controls';
import { clearSent } from '../ui/fields';
import { primaryAction } from '../ui/surfaces';
import { base64OfDataUrl } from '../work-items/detailMode';
import Marked, { markerText } from './Marked';
import {
    type Detail,
    type Image,
    type Limits,
    nextKey,
    type Point,
    requirementPath,
    type Section,
    type Shape,
    SHAPES,
} from './types';

// The editor of the next version (issue 72, ANF-01, ANF-07): title, numbered sections with texts and
// images, markers drawn on the images. Saving sends the whole version on top of the one it was made on;
// the server refuses it when someone saved in between.

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const plain = 'rounded-md border border-zinc-300 px-3 py-1 dark:border-zinc-600';

function readAsBase64(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(base64OfDataUrl(typeof reader.result === 'string' ? reader.result : ''));
        reader.onerror = () => reject(reader.error ?? new Error('read'));
        reader.readAsDataURL(file);
    });
}

interface Draft {
    shape: Shape;
    from: Point | null;
    to: Point | null;
    label: string;
}

const EMPTY: Draft = { shape: 'arrow', from: null, to: null, label: '' };

/** A coordinate field's value: a whole number, or `null` while empty or not a number. */
function coordinate(text: string): number | null {
    const value = Number.parseInt(text, 10);
    return Number.isNaN(value) ? null : value;
}

function PointFields({
    id,
    name,
    point,
    scale,
    onChange,
}: {
    id: string;
    name: 'from' | 'to';
    point: Point | null;
    scale: number;
    onChange: (point: Point | null) => void;
}) {
    const set = (axis: 'x' | 'y', text: string) => {
        const value = coordinate(text);
        const other = point?.[axis === 'x' ? 'y' : 'x'] ?? 0;
        onChange(value === null ? null : axis === 'x' ? { x: value, y: other } : { x: other, y: value });
    };
    return (
        <>
            {(['x', 'y'] as const).map((axis) => (
                <label key={axis} className="block text-sm">
                    {t(`requirements.point.${name}.${axis}`)}
                    <Field
                        uiId={`requirements.point:${id}.${name}-${axis}`}
                        label={t(`requirements.point.${name}.${axis}`)}
                        labelled
                        type="number"
                        min={0}
                        max={scale}
                        value={point === null ? '' : String(point[axis])}
                        onChange={(event) => set(axis, event.target.value)}
                        className={field}
                    />
                </label>
            ))}
        </>
    );
}

function ImageEditor({
    image,
    sectionKey,
    index,
    spaceId,
    limits,
    onChange,
    onRemove,
}: {
    image: Image;
    sectionKey: string;
    index: number;
    spaceId: number;
    limits: Limits;
    onChange: (image: Image) => void;
    onRemove: () => void;
}) {
    const [draft, setDraft] = useState<Draft>(EMPTY);
    const id = `${sectionKey}-${index}`;
    const full = image.markers.length >= limits.markers;
    const ready = draft.from !== null && draft.to !== null;
    const add = () => {
        if (draft.from === null || draft.to === null) return;
        onChange({
            ...image,
            markers: [
                ...image.markers,
                { shape: draft.shape, from: draft.from, to: draft.to, label: draft.label.trim() },
            ],
        });
        setDraft((current) => ({ ...EMPTY, shape: current.shape, label: clearSent(draft.label)(current.label) }));
    };
    // A click on the image sets the start, the next one the end; the fields below say the same in numbers.
    const point = (at: Point) =>
        setDraft((current) =>
            current.from === null || current.to !== null ? { ...current, from: at, to: null } : { ...current, to: at },
        );
    return (
        <div className="mb-3 rounded-md border border-zinc-300 p-2 dark:border-zinc-700">
            <Marked
                image={image}
                spaceId={spaceId}
                scale={limits.scale}
                pending={draft.to === null ? draft.from : null}
                onPoint={full ? undefined : point}
            />
            <label className="block text-sm">
                {t('requirements.imageAlt', { index: String(index + 1), key: sectionKey })}
                <Field
                    uiId={`requirements.alt:${id}`}
                    label={t('requirements.imageAlt', { index: String(index + 1), key: sectionKey })}
                    labelled
                    maxLength={limits.label}
                    value={image.alt}
                    onChange={(event) => onChange({ ...image, alt: event.target.value })}
                    className={field}
                />
            </label>
            <fieldset className="mt-2">
                <legend className="text-sm font-semibold">{t('requirements.newMarker')}</legend>
                <p className="text-sm">{t('requirements.drawHint', { scale: String(limits.scale) })}</p>
                <label className="block text-sm">
                    {t('requirements.shapeField')}
                    <Select
                        uiId={`requirements.shape:${id}`}
                        label={t('requirements.shapeField')}
                        labelled
                        value={draft.shape}
                        options={SHAPES.map((shape) => ({ value: shape, label: t(`requirements.shape.${shape}`) }))}
                        onChange={(event) => setDraft({ ...draft, shape: event.target.value as Shape })}
                        className={field}
                    />
                </label>
                <div className="flex flex-wrap gap-2">
                    <PointFields
                        id={id}
                        name="from"
                        point={draft.from}
                        scale={limits.scale}
                        onChange={(from) => setDraft({ ...draft, from })}
                    />
                    <PointFields
                        id={id}
                        name="to"
                        point={draft.to}
                        scale={limits.scale}
                        onChange={(to) => setDraft({ ...draft, to })}
                    />
                </div>
                <label className="block text-sm">
                    {t('requirements.markerLabel')}
                    <Field
                        uiId={`requirements.marker-label:${id}`}
                        label={t('requirements.markerLabel')}
                        labelled
                        maxLength={limits.label}
                        value={draft.label}
                        onChange={(event) => setDraft({ ...draft, label: event.target.value })}
                        className={field}
                    />
                </label>
                <ActionButton
                    uiId={`requirements.mark:${id}`}
                    label={t('requirements.addMarker')}
                    disabledReason={full ? t('requirements.limitReached') : ready ? null : t('requirements.needPoints')}
                    onPress={add}
                    className={`${plain} mt-2`}
                />
            </fieldset>
            <ol className="text-sm">
                {image.markers.map((marker, markerIndex) => (
                    <li key={markerIndex} className="flex flex-wrap items-center gap-2">
                        <span>
                            {markerIndex + 1}. {markerText(marker)}
                        </span>
                        <ActionButton
                            uiId={`requirements.unmark:${id}.${markerIndex}`}
                            label={t('requirements.removeMarker', { index: String(markerIndex + 1) })}
                            onPress={() =>
                                onChange({ ...image, markers: image.markers.filter((_, at) => at !== markerIndex) })
                            }
                            className="inline-flex py-1 underline"
                        />
                    </li>
                ))}
            </ol>
            <ActionButton
                uiId={`requirements.unimage:${id}`}
                label={t('requirements.removeImage', { index: String(index + 1), key: sectionKey })}
                onPress={onRemove}
                className="inline-flex py-1 underline"
            />
        </div>
    );
}

export default function Editor({
    requirement,
    limits,
    onClose,
}: {
    requirement: Detail;
    limits: Limits;
    onClose: () => void;
}) {
    const [title, setTitle] = useState(requirement.version.title);
    const [sections, setSections] = useState<Section[]>(requirement.version.sections);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const spaceId = requirement.space.id;

    const change = (index: number, next: Section) =>
        setSections((all) => all.map((section, at) => (at === index ? next : section)));

    const upload = async (index: number, event: ChangeEvent<HTMLInputElement>) => {
        const chosen = event.target.files?.[0];
        if (chosen === undefined) {
            setError(t('requirements.chooseImage'));
            return;
        }
        setBusy(true);
        setError(null);
        try {
            const stored = (await command('POST', `/api/spaces/${spaceId}/files`, {
                name: chosen.name,
                content: await readAsBase64(chosen),
            })) as { id: number };
            const section = sections[index];
            if (section !== undefined) {
                change(index, {
                    ...section,
                    images: [...section.images, { file_id: stored.id, alt: chosen.name, markers: [] }],
                });
            }
            event.target.value = '';
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    };

    const save = async () => {
        setBusy(true);
        setError(null);
        try {
            await command('PUT', requirementPath(requirement.id), {
                base_version: requirement.current_version,
                title,
                sections,
            });
            onClose();
            router.visit(`/requirements/${requirement.id}`);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
            setBusy(false);
        }
    };

    return (
        <div className="mb-6 flex max-w-2xl flex-col gap-3">
            <label className="block text-sm">
                {t('requirements.titleField')}
                <Field
                    uiId="requirements.edit-title"
                    label={t('requirements.titleField')}
                    labelled
                    maxLength={limits.title}
                    value={title}
                    onChange={(event) => setTitle(event.target.value)}
                    error={error}
                    errorId="requirements-edit-error"
                    className={field}
                />
            </label>
            {sections.map((section, index) => (
                <fieldset key={index} className="rounded-md border border-zinc-300 p-3 dark:border-zinc-700">
                    <legend className="font-semibold">{section.key}</legend>
                    <label className="block text-sm">
                        {t('requirements.sectionKey', { index: String(index + 1) })}
                        <Field
                            uiId={`requirements.key:${index}`}
                            label={t('requirements.sectionKey', { index: String(index + 1) })}
                            labelled
                            maxLength={11}
                            value={section.key}
                            onChange={(event) => change(index, { ...section, key: event.target.value })}
                            className={field}
                        />
                    </label>
                    <label className="block text-sm">
                        {t('requirements.sectionHeading', { key: section.key })}
                        <Field
                            uiId={`requirements.heading:${index}`}
                            label={t('requirements.sectionHeading', { key: section.key })}
                            labelled
                            maxLength={limits.heading}
                            value={section.heading}
                            onChange={(event) => change(index, { ...section, heading: event.target.value })}
                            className={field}
                        />
                    </label>
                    <label className="block text-sm">
                        {t('requirements.sectionText', { key: section.key })}
                        <TextArea
                            uiId={`requirements.text:${index}`}
                            label={t('requirements.sectionText', { key: section.key })}
                            labelled
                            rows={3}
                            maxLength={limits.text}
                            value={section.text}
                            onChange={(event) => change(index, { ...section, text: event.target.value })}
                            className={field}
                        />
                    </label>
                    {section.images.map((image, imageIndex) => (
                        <ImageEditor
                            key={imageIndex}
                            image={image}
                            sectionKey={section.key}
                            index={imageIndex}
                            spaceId={spaceId}
                            limits={limits}
                            onChange={(next) =>
                                change(index, {
                                    ...section,
                                    images: section.images.map((current, at) => (at === imageIndex ? next : current)),
                                })
                            }
                            onRemove={() =>
                                change(index, {
                                    ...section,
                                    images: section.images.filter((_, at) => at !== imageIndex),
                                })
                            }
                        />
                    ))}
                    <div className="flex flex-wrap gap-2">
                        {section.images.length < limits.images && (
                            <label className="block text-sm">
                                {t('requirements.addImage', { key: section.key })}
                                <Field
                                    uiId={`requirements.image:${index}`}
                                    label={t('requirements.addImage', { key: section.key })}
                                    labelled
                                    type="file"
                                    accept="image/*"
                                    disabled={busy}
                                    onChange={(event) => void upload(index, event)}
                                    className="mt-1 block"
                                />
                            </label>
                        )}
                        <ActionButton
                            uiId={`requirements.unsection:${index}`}
                            label={t('requirements.removeSection', { key: section.key })}
                            onPress={() => setSections((all) => all.filter((_, at) => at !== index))}
                            className="inline-flex py-1 underline"
                        />
                    </div>
                </fieldset>
            ))}
            <div className="flex flex-wrap gap-2">
                <ActionButton
                    uiId="requirements.add-section"
                    label={t('requirements.addSection')}
                    disabledReason={sections.length >= limits.sections ? t('requirements.limitReached') : null}
                    onPress={() =>
                        setSections((all) => [...all, { key: nextKey(all), heading: '', text: '', images: [] }])
                    }
                    className={plain}
                />
            </div>
            <FieldError id="requirements-edit-error" error={error} />
            <div className="flex flex-wrap gap-2">
                <ActionButton
                    uiId="requirements.save"
                    label={t('requirements.save', { version: String(requirement.current_version + 1) })}
                    disabledReason={busy ? t('ui.busy') : null}
                    onPress={() => void save()}
                    className={`${primaryAction} px-4 py-2`}
                />
                <ActionButton
                    uiId="requirements.cancel"
                    label={t('requirements.cancel')}
                    onPress={onClose}
                    className={plain}
                />
            </div>
        </div>
    );
}
