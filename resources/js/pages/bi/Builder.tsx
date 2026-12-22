import { router } from '@inertiajs/react';
import { useState, type ChangeEvent, type ReactNode } from 'react';

import {
    FORM_KINDS,
    emptySpec,
    parseSpec,
    withTile,
    withoutTile,
    type ModelView,
    type Spec,
    type SpecError,
    type TileAnswer,
    type TileForm,
} from '../../bi/builder';
import Tiles from '../../bi/Tiles';
import { CommandError, command } from '../../http/command';
import { t, type TextKey } from '../../i18n';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert, Field, Select, TextArea } from '../../ui/controls';
import { clearSent } from '../../ui/fields';
import { primaryAction } from '../../ui/surfaces';

interface Props {
    models: ModelView[];
    dashboard: { id: number; title: string; latest: number; spec: Spec } | null;
    editableSpaces: { id: number; name: string }[];
    space: number | null;
    /** The spec of a dashboard to copy, such as a certified one (issue 417). */
    start: Spec | null;
    /** Whether a provider is configured for the chat (issue 416); without one the page offers no chat. */
    chat: boolean;
}

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const label = 'block text-sm';
const secondary = 'rounded-md border border-zinc-300 px-4 py-2 dark:border-zinc-600';

interface ChoiceProps {
    uiId: string;
    text: string;
    value: string;
    options: { value: string; label: string }[];
    onChange: (event: ChangeEvent<HTMLSelectElement>) => void;
}

/** A choice with its label beside it (`for`), so its name is the label alone, not the label and its options. */
function Choice({ uiId, text, value, options, onChange }: ChoiceProps) {
    const id = `field-${uiId.replace(/[^a-z0-9]+/gi, '-')}`;
    return (
        <div className={label}>
            <label htmlFor={id}>{text}</label>
            <Select
                id={id}
                uiId={uiId}
                label={text}
                labelled
                value={value}
                options={options}
                onChange={onChange}
                className={field}
            />
        </div>
    );
}

function firstForm(models: ModelView[]): TileForm {
    const model = models[0];
    return {
        title: '',
        model: model?.name ?? '',
        measure: model?.measures[0]?.name ?? '',
        dimension: '',
        grain: model?.time_grains.includes('week') ? 'week' : '',
        kind: 'line',
    };
}

function messageOf(error: unknown): string {
    if (error instanceof CommandError && error.status === 409) return t('bi.builder.conflict');
    return t('bi.builder.saveFailed', { message: error instanceof Error ? error.message : String(error) });
}

/** The form of one new tile: model, measure, grouping, time grain and kind, from the models the person sees. */
function TileFields({
    models,
    form,
    onChange,
}: {
    models: ModelView[];
    form: TileForm;
    onChange: (form: TileForm) => void;
}) {
    const model = models.find((candidate) => candidate.name === form.model);
    const none = { value: '', label: t('bi.builder.none') };
    const set = (part: Partial<TileForm>) => onChange({ ...form, ...part });
    return (
        <fieldset className="mb-4 flex flex-wrap items-end gap-2">
            <legend className="mb-2 font-semibold">{t('bi.builder.newTile')}</legend>
            <label className={label}>
                {t('bi.builder.tileTitle')}
                <Field
                    uiId="bi.builder.tileTitle"
                    label={t('bi.builder.tileTitle')}
                    labelled
                    value={form.title}
                    maxLength={200}
                    onChange={(event) => set({ title: event.target.value })}
                    className={field}
                />
            </label>
            <Choice
                uiId="bi.builder.model"
                text={t('bi.builder.model')}
                value={form.model}
                options={models.map((candidate) => ({ value: candidate.name, label: candidate.name }))}
                onChange={(event) => set({ model: event.target.value, measure: '', dimension: '', grain: '' })}
            />
            <Choice
                uiId="bi.builder.measure"
                text={t('bi.builder.measure')}
                value={form.measure}
                options={[
                    none,
                    ...(model?.measures ?? []).map((measure) => ({ value: measure.name, label: measure.name })),
                ]}
                onChange={(event) => set({ measure: event.target.value })}
            />
            <Choice
                uiId="bi.builder.dimension"
                text={t('bi.builder.dimension')}
                value={form.dimension}
                options={[
                    none,
                    ...(model?.dimensions ?? []).map((dimension) => ({
                        value: dimension.name,
                        label: dimension.name,
                    })),
                ]}
                onChange={(event) => set({ dimension: event.target.value })}
            />
            <Choice
                uiId="bi.builder.grain"
                text={t('bi.builder.grain')}
                value={form.grain}
                options={[
                    none,
                    ...(model?.time_grains ?? []).map((grain) => ({
                        value: grain,
                        label: t(`bi.grains.${grain}` as TextKey),
                    })),
                ]}
                onChange={(event) => set({ grain: event.target.value })}
            />
            <Choice
                uiId="bi.builder.kind"
                text={t('bi.builder.kind')}
                value={form.kind}
                options={FORM_KINDS.map((kind) => ({ value: kind, label: t(`bi.kinds.${kind}`) }))}
                onChange={(event) => set({ kind: event.target.value as TileForm['kind'] })}
            />
        </fieldset>
    );
}

/**
 * The spec as editable JSON behind a button; applied only when it parses as an object. Shown only when opened,
 * so no hidden field takes room among the actions (DS-A11Y-08).
 */
function JsonPanel({ spec, onApply }: { spec: Spec; onApply: (spec: Spec) => void }) {
    const [open, setOpen] = useState(false);
    const [text, setText] = useState(() => JSON.stringify(spec, null, 2));
    const [invalid, setInvalid] = useState(false);
    const [shown, setShown] = useState(spec);
    if (shown !== spec) {
        setShown(spec);
        setText(JSON.stringify(spec, null, 2));
    }
    return (
        <div className="mb-4">
            <ActionButton
                uiId="bi.builder.showJson"
                label={t('bi.builder.json')}
                expanded={open}
                className={`${secondary} mb-2`}
                onPress={() => setOpen(!open)}
            />
            {open && (
                <>
                    <TextArea
                        uiId="bi.builder.json"
                        label={t('bi.builder.jsonField')}
                        value={text}
                        rows={12}
                        onChange={(event) => setText(event.target.value)}
                        className={`${field} font-mono`}
                    />
                    {invalid && <Alert>{t('bi.builder.jsonInvalid')}</Alert>}
                    <ActionButton
                        uiId="bi.builder.applyJson"
                        label={t('bi.builder.applyJson')}
                        className={`${secondary} mt-2`}
                        onPress={() => {
                            const parsed = parseSpec(text);
                            setInvalid('error' in parsed);
                            if ('spec' in parsed) onApply(parsed.spec);
                        }}
                    />
                </>
            )}
        </div>
    );
}

function TileList({ spec, onRemove }: { spec: Spec; onRemove: (id: string) => void }) {
    if (spec.tiles.length === 0) return <p className="mb-4">{t('bi.builder.noTiles')}</p>;
    return (
        <ul aria-label={t('bi.builder.tiles')} className="mb-4 space-y-2">
            {spec.tiles.map((tile) => (
                <li key={tile.id} className="flex flex-wrap items-center gap-3">
                    <span>
                        {tile.title} ({t(`bi.kinds.${tile.chart.kind}`)})
                    </span>
                    <ActionButton
                        uiId={`bi.builder.removeTile:${tile.id}`}
                        label={t('bi.builder.removeTile', { title: tile.title })}
                        className="inline-flex py-1 underline"
                        onPress={() => onRemove(tile.id)}
                    />
                </li>
            ))}
        </ul>
    );
}

interface ChatEntry {
    role: 'user' | 'assistant';
    content: string;
}

interface Turn {
    answer: string | null;
    proposal: Spec | null;
    stopped: string | null;
}

/**
 * The chat (issue 416, BI-08): a question goes to the configured LLM, which may only call the person's own
 * commands; a proposed spec is taken over into the builder, and saving stays the person's click.
 */
function ChatPanel({ onProposal }: { onProposal: (spec: Spec) => void }) {
    const [question, setQuestion] = useState('');
    const [history, setHistory] = useState<ChatEntry[]>([]);
    const [proposal, setProposal] = useState<Spec | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    async function ask() {
        const sent = question;
        setBusy(true);
        setFailure(null);
        try {
            const turn = (await command('POST', '/api/bi/chat', { question: sent, history })) as Turn;
            const answer = turn.answer ?? (turn.proposal ? t('bi.chat.proposed') : t('bi.chat.noAnswer'));
            setHistory([...history, { role: 'user', content: sent }, { role: 'assistant', content: answer }]);
            setProposal(turn.proposal);
            setQuestion(clearSent(sent));
        } catch (error) {
            setFailure(
                error instanceof CommandError && error.status === 404
                    ? t('bi.chat.noProvider')
                    : t('bi.chat.failed', { message: error instanceof Error ? error.message : String(error) }),
            );
        }
        setBusy(false);
    }

    return (
        <section aria-label={t('bi.chat.title')} className="mb-4">
            <h2 className="mb-2 text-lg font-semibold">{t('bi.chat.title')}</h2>
            {history.length > 0 && (
                <ol aria-label={t('bi.chat.history')} className="mb-2 space-y-2 text-sm">
                    {history.map((entry, index) => (
                        <li key={index}>
                            <span className="font-semibold">
                                {entry.role === 'user' ? t('bi.chat.you') : t('bi.chat.model')}
                            </span>{' '}
                            {entry.content}
                        </li>
                    ))}
                </ol>
            )}
            <div className="mb-2 flex flex-wrap items-end gap-2">
                <label className={label}>
                    {t('bi.chat.question')}
                    <Field
                        uiId="bi.chat.question"
                        label={t('bi.chat.question')}
                        labelled
                        value={question}
                        maxLength={2000}
                        onChange={(event) => setQuestion(event.target.value)}
                        className={field}
                    />
                </label>
                <ActionButton
                    uiId="bi.chat.ask"
                    label={t('bi.chat.ask')}
                    disabledReason={busy ? t('ui.busy') : question.trim() === '' ? t('bi.chat.empty') : null}
                    className={secondary}
                    onPress={() => void ask()}
                />
                {proposal !== null && (
                    <ActionButton
                        uiId="bi.chat.take"
                        label={t('bi.chat.take')}
                        className={`${primaryAction} px-4 py-2`}
                        onPress={() => {
                            onProposal(proposal);
                            setProposal(null);
                        }}
                    />
                )}
            </div>
            {failure !== null && <Alert>{failure}</Alert>}
        </section>
    );
}

// The manual builder (issue 414, BI-12): the same spec and validator as the chat, usable without any LLM.
export default function Builder({ models, dashboard, editableSpaces: spaces, space, start, chat }: Props) {
    const [spec, setSpec] = useState<Spec>(
        () =>
            dashboard?.spec ?? (start ? { ...start, title: t('bi.copyTitle', { title: start.title }) } : emptySpec('')),
    );
    const [form, setForm] = useState<TileForm>(() => firstForm(models));
    const [spaceId, setSpaceId] = useState(String(space ?? spaces[0]?.id ?? ''));
    const [errors, setErrors] = useState<SpecError[] | null>(null);
    const [preview, setPreview] = useState<TileAnswer[] | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    function change(next: Spec) {
        setSpec(next);
        setErrors(null);
        setPreview(null);
    }

    async function check() {
        setBusy(true);
        setFailure(null);
        try {
            const answer = (await command('POST', '/api/bi/spec/validate', { spec })) as {
                valid: boolean;
                errors: SpecError[];
            };
            setErrors(answer.errors);
            const answers: TileAnswer[] = [];
            for (const tile of answer.valid ? spec.tiles : []) {
                try {
                    answers.push({
                        id: tile.id,
                        answer: (await command('POST', '/api/bi/query', tile.query)) as TileAnswer['answer'],
                    });
                } catch (error) {
                    answers.push({ id: tile.id, status: error instanceof CommandError ? error.status : 0 });
                }
            }
            setPreview(answer.valid ? answers : null);
        } catch (error) {
            setFailure(messageOf(error));
        }
        setBusy(false);
    }

    async function save() {
        setBusy(true);
        setFailure(null);
        try {
            const saved = (
                dashboard === null
                    ? await command('POST', `/api/spaces/${spaceId}/bi-dashboards`, { spec, origin: 'builder' })
                    : await command('POST', `/api/bi/dashboards/${dashboard.id}/versions`, {
                          spec,
                          origin: 'builder',
                          base: dashboard.latest,
                      })
            ) as { id: number };
            router.visit(`/bi/dashboards/${saved.id}`);
        } catch (error) {
            setFailure(messageOf(error));
            setBusy(false);
        }
    }

    const busyReason = busy ? t('ui.busy') : null;
    return (
        <Page title={dashboard === null ? t('bi.builder.title') : dashboard.title}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{t('bi.builder.intro')}</p>
            <ActionLink uiId="bi.back" label={t('bi.back')} href="/bi" className="mb-4 inline-block py-1 underline" />
            <div className="mb-4 flex flex-wrap items-end gap-2">
                <label className={label}>
                    {t('bi.builder.dashboardTitle')}
                    <Field
                        uiId="bi.builder.title"
                        label={t('bi.builder.dashboardTitle')}
                        labelled
                        value={spec.title}
                        maxLength={200}
                        onChange={(event) => change({ ...spec, title: event.target.value })}
                        className={field}
                    />
                </label>
                {dashboard === null && (
                    <Choice
                        uiId="bi.builder.space"
                        text={t('bi.builder.space')}
                        value={spaceId}
                        options={spaces.map((choice) => ({ value: String(choice.id), label: choice.name }))}
                        onChange={(event) => setSpaceId(event.target.value)}
                    />
                )}
            </div>
            {chat && <ChatPanel onProposal={change} />}
            <TileList spec={spec} onRemove={(id) => change(withoutTile(spec, id))} />
            <TileFields models={models} form={form} onChange={setForm} />
            <ActionButton
                uiId="bi.builder.addTile"
                label={t('bi.builder.addTile')}
                className={`${secondary} mb-4`}
                onPress={() => {
                    change(withTile(spec, form));
                    setForm({ ...form, title: '' });
                }}
            />
            <JsonPanel spec={spec} onApply={change} />
            <div className="mb-4 flex flex-wrap gap-2">
                <ActionButton
                    uiId="bi.builder.check"
                    label={t('bi.builder.check')}
                    disabledReason={busyReason}
                    className={secondary}
                    onPress={() => void check()}
                />
                <ActionButton
                    uiId="bi.builder.save"
                    label={t('bi.builder.save')}
                    disabledReason={busyReason}
                    className={`${primaryAction} px-4 py-2`}
                    onPress={() => void save()}
                />
            </div>
            {failure !== null && <Alert className="mb-4">{failure}</Alert>}
            {errors !== null && errors.length === 0 && (
                <p role="status" className="mb-4">
                    {t('bi.builder.valid')}
                </p>
            )}
            {errors !== null && errors.length > 0 && (
                <Alert className="mb-4">{errors.map((error) => `${error.path}: ${error.message}`).join(' · ')}</Alert>
            )}
            {preview !== null && (
                <section aria-label={t('bi.builder.preview')}>
                    <h2 className="mb-2 text-lg font-semibold">{t('bi.builder.preview')}</h2>
                    <Tiles tiles={spec.tiles} answers={preview} />
                </section>
            )}
        </Page>
    );
}

Builder.layout = (page: ReactNode) => <Shell>{page}</Shell>;
