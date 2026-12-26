import { router } from '@inertiajs/react';
import { useEffect, useRef, useState, type ReactNode } from 'react';

import LabelledArea from '../../bi/LabelledArea';
import { LAYERS, addNode, emptyPipeline, type Layer, type Pipeline } from '../../bi/pipeline';
import PipelineCanvas from '../../bi/PipelineCanvas';
import PipelineList, { RemoveButton } from '../../bi/PipelineList';
import PipelineNode, { type DraftProps } from '../../bi/PipelineNode';
import { field, pressable, secondary } from '../../bi/pipelineStyles';
import { CommandError, command } from '../../http/command';
import { t } from '../../i18n';
import { NARROW_WIDTH } from '../../shell/chat';
import Page from '../../shell/Page';
import Shell from '../../shell/Shell';
import { ActionButton, ActionLink, Alert, Field, Select } from '../../ui/controls';
import { primaryAction } from '../../ui/surfaces';

interface Saved {
    key: string;
    title: string;
    version: number;
    spec: Pipeline;
    file: string;
    gitLinked: boolean;
}

interface Props {
    /** The latest version; null for a new pipeline. */
    pipeline: Saved | null;
    mayAuthor: boolean;
    mayPython: boolean;
    /** The catalog services within the author's clearance. */
    services: string[];
}

type View = 'canvas' | 'list' | 'code';
interface Problem {
    line: number;
    reason: string;
}
interface Checked {
    file: string | null;
    spec: Pipeline | null;
    problems: Problem[];
}
/** Two forms of one draft as the server gave them: while neither changed, no view needs to ask again. */
interface Forms {
    file: string;
    spec: Pipeline;
}
type Outcome =
    | { kind: 'done'; text: string }
    | { kind: 'failed'; text: string }
    | { kind: 'problems'; list: Problem[] };

const isNarrow = () => window.matchMedia(`(max-width: ${NARROW_WIDTH - 1}px)`).matches;

/** Key, title, schedule and description: the header of the file. */
function Header({ spec, isNew, locked, onChange }: DraftProps & { isNew: boolean }) {
    const readOnly = locked !== null;
    const set = (part: Partial<Pipeline>) => onChange({ ...spec, ...part });
    return (
        <div className="mb-4">
            <div className="mb-2 flex flex-wrap items-end gap-2">
                <label className="block text-sm">
                    {t('pipelines.key')}
                    <Field
                        uiId="bi.pipeline.key"
                        label={t('pipelines.key')}
                        labelled
                        value={spec.key}
                        maxLength={41}
                        readOnly={readOnly || !isNew}
                        onChange={(event) => set({ key: event.target.value })}
                        className={field}
                    />
                </label>
                <label className="block text-sm">
                    {t('pipelines.name')}
                    <Field
                        uiId="bi.pipeline.title"
                        label={t('pipelines.name')}
                        labelled
                        value={spec.title}
                        maxLength={120}
                        readOnly={readOnly}
                        onChange={(event) => set({ title: event.target.value })}
                        className={field}
                    />
                </label>
                <div className="block text-sm">
                    <label htmlFor="pipeline-schedule">{t('pipelines.schedule')}</label>
                    <Select
                        id="pipeline-schedule"
                        uiId="bi.pipeline.schedule"
                        label={t('pipelines.schedule')}
                        labelled
                        value={spec.schedule ?? ''}
                        disabled={readOnly}
                        options={[
                            { value: '', label: t('pipelines.schedules.none') },
                            ...(['@hourly', '@daily', '@weekly'] as const).map((value) => ({
                                value,
                                label: t(`pipelines.schedules.${value}`),
                            })),
                        ]}
                        onChange={(event) => set({ schedule: event.target.value || null })}
                        className={field}
                    />
                </div>
            </div>
            {isNew && <p className="text-sm text-zinc-600 dark:text-zinc-400">{t('pipelines.keyHint')}</p>}
            <LabelledArea
                uiId="bi.pipeline.doc"
                text="pipelines.doc"
                rows={2}
                value={spec.doc}
                readOnly={readOnly}
                onChange={(doc) => set({ doc })}
            />
        </div>
    );
}

function AddButtons({ mayPython, onAdd }: { mayPython: boolean; onAdd: (layer: Layer, python: boolean) => void }) {
    return (
        <div className="mb-4 flex flex-wrap gap-2">
            {LAYERS.map((layer) => (
                <ActionButton
                    key={layer}
                    uiId={`bi.pipeline.add:${layer}`}
                    label={t('pipelines.addNode', { layer: t(`pipelines.layers.${layer}`) })}
                    className={pressable(false)}
                    onPress={() => onAdd(layer, false)}
                />
            ))}
            {mayPython &&
                (['silver', 'gold'] as const).map((layer) => (
                    <ActionButton
                        key={layer}
                        uiId={`bi.pipeline.addPython:${layer}`}
                        label={t('pipelines.addPython', { layer: t(`pipelines.layers.${layer}`) })}
                        className={pressable(false)}
                        onPress={() => onAdd(layer, true)}
                    />
                ))}
        </div>
    );
}

/** What came of the last action. The status line is always there, so a screen reader hears its text change. */
function Report({ outcome, busy }: { outcome: Outcome | null; busy: boolean }) {
    if (outcome === null || outcome.kind === 'done') {
        return (
            <p role="status" className="mb-4">
                {busy ? t('ui.busy') : outcome?.text}
            </p>
        );
    }
    if (outcome.kind === 'failed') return <Alert className="mb-4">{outcome.text}</Alert>;
    return (
        <Alert className="mb-4">
            {t('pipelines.problems')}
            {outcome.list.map(({ line, reason }, index) => (
                <span key={index} className="block">
                    {line > 0 ? t('pipelines.line', { line: String(line), reason }) : reason}
                </span>
            ))}
        </Alert>
    );
}

/** Whether pipeline `key` stands at another version than `version`: only then a refused save is a conflict. */
async function movedOn(key: string, version: number): Promise<boolean> {
    const latest = (await command('GET', `/api/bi/pipelines/${key}`).catch(() => null)) as { version: number } | null;
    return latest !== null && latest.version !== version;
}

function failure(error: unknown): Outcome {
    const message = error instanceof Error ? error.message : String(error);
    return { kind: 'failed', text: t('pipelines.failed', { message }) };
}

/**
 * The editor of a pipeline (issue 422, okf/architecture/bi-pipeline-editor.md): one draft as canvas, list and code.
 * Only the server turns a spec into a file and back; a draft with problems keeps the view that is open.
 */
export default function PipelineEditor({ pipeline, mayAuthor, mayPython, services }: Props) {
    const [narrow] = useState(isNarrow);
    const [view, setView] = useState<View>(narrow ? 'list' : 'canvas');
    const [forms, setForms] = useState<Forms>(() => pipeline ?? { file: '', spec: emptyPipeline() });
    const [spec, setSpec] = useState(forms.spec);
    const [text, setText] = useState(forms.file);
    const [version, setVersion] = useState(pipeline?.version ?? 0);
    const [open, setOpen] = useState<string | null>(null);
    const [outcome, setOutcome] = useState<Outcome | null>(null);
    const [busy, setBusy] = useState(false);
    const running = useRef(false);
    /** The draft as it is now, for an answer that comes later. */
    const now = useRef({ spec, text });
    useEffect(() => {
        now.current = { spec, text };
    }, [spec, text]);

    const locked = mayAuthor ? null : t('pipelines.readOnly');
    const change = (next: Pipeline) => {
        setSpec(next);
        setOutcome(null);
    };

    /**
     * Runs `work`, one at a time; what it throws becomes the message. The buttons stay on, because a button that
     * turns off loses the keyboard focus.
     */
    async function run(work: () => Promise<void>) {
        if (running.current) return;
        running.current = true;
        setBusy(true);
        setOutcome(null);
        try {
            await work();
        } catch (error) {
            setOutcome(failure(error));
        }
        setBusy(false);
        running.current = false;
    }

    /** Both forms of the draft, checked by the server; null when it has problems, which are then shown. */
    async function check(): Promise<Forms | null> {
        const body = view === 'code' ? { file: text } : { spec };
        const answer = (await command('POST', '/api/bi/pipeline-draft', body)) as Checked;
        if (now.current.spec !== spec || now.current.text !== text) {
            // Typed while the server checked: the answer is of an older draft and must not replace the newer one.
            setOutcome({ kind: 'failed', text: t('pipelines.typedOn') });
            return null;
        }
        if (answer.file === null || answer.spec === null) {
            setOutcome({ kind: 'problems', list: answer.problems });
            return null;
        }
        const checked = { file: answer.file, spec: answer.spec };
        if (pipeline !== null && checked.spec.key !== pipeline.key) {
            setOutcome({ kind: 'failed', text: t('pipelines.keyFixed', { key: pipeline.key }) });
            return null;
        }
        take(checked);
        return checked;
    }

    function take(checked: Forms) {
        setForms(checked);
        setSpec(checked.spec);
        setText(checked.file);
    }

    function show(next: View) {
        const crossing = (view === 'code') !== (next === 'code');
        if (!crossing) {
            setView(next);
            return;
        }
        // Not changed since the server gave both forms (also a new, empty one): nothing to ask.
        if (view === 'code' ? text === forms.file : spec === forms.spec) {
            take(forms);
            setOutcome(null);
            setView(next);
            return;
        }
        void run(async () => {
            if (await check()) setView(next);
        });
    }

    const save = () =>
        run(async () => {
            const checked = await check();
            if (checked === null) return;
            if (pipeline?.gitLinked) {
                const path = `/api/bi/pipelines/${pipeline.key}/merge-requests`;
                const { branch } = (await command('POST', path, { file: checked.file })) as { branch: string };
                setOutcome({ kind: 'done', text: t('pipelines.proposed', { branch }) });
                return;
            }
            const body = { file: checked.file, base: version };
            let saved: { key: string; version: number };
            try {
                saved = (await command('POST', '/api/bi/pipelines', body)) as typeof saved;
            } catch (error) {
                const refused = error instanceof CommandError && error.status === 409;
                if (!refused || !(await movedOn(checked.spec.key, version))) throw error;
                setOutcome({ kind: 'failed', text: t('pipelines.conflict') });
                return;
            }
            setVersion(saved.version);
            setOutcome({ kind: 'done', text: t('pipelines.saved', { number: String(saved.version) }) });
            // The same editor under the pipeline's own address: what was typed meanwhile stays.
            if (pipeline === null) {
                router.visit(`/bi/pipelines/${saved.key}`, { preserveState: true, preserveScroll: true });
            }
        });

    const draft = { spec, locked, onChange: change };
    const opened = spec.nodes.find((node) => node.name === open);
    const views: View[] = narrow ? ['list', 'code'] : ['canvas', 'list', 'code'];
    return (
        <Page title={pipeline === null ? t('pipelines.new') : pipeline.title}>
            <p className="mb-4 max-w-prose text-zinc-700 dark:text-zinc-300">{locked ?? t('pipelines.intro')}</p>
            <ActionLink
                uiId="bi.back"
                label={t('pipelines.back')}
                href="/bi"
                className="mb-4 inline-block py-1 underline"
            />
            <div role="group" aria-label={t('pipelines.view')} className="mb-4 flex flex-wrap items-center gap-2">
                {views.map((each) => (
                    <ActionButton
                        key={each}
                        uiId={`bi.pipeline.view:${each}`}
                        label={t(`pipelines.views.${each}`)}
                        aria-pressed={view === each}
                        className={pressable(view === each)}
                        onPress={() => show(each)}
                    />
                ))}
                {version > 0 && <span className="text-sm">{t('pipelines.version', { number: String(version) })}</span>}
            </div>
            {view === 'code' ? (
                <LabelledArea
                    uiId="bi.pipeline.code"
                    text="pipelines.code"
                    rows={24}
                    mono
                    value={text}
                    readOnly={locked !== null}
                    onChange={(next) => {
                        setText(next);
                        setOutcome(null);
                    }}
                />
            ) : (
                <>
                    <Header {...draft} isNew={pipeline === null} />
                    {mayAuthor && (
                        <AddButtons
                            mayPython={mayPython}
                            onAdd={(layer, python) => {
                                const added = addNode(spec, layer, open, python);
                                change(added.spec);
                                setOpen(added.name);
                            }}
                        />
                    )}
                </>
            )}
            {view === 'canvas' && (
                <>
                    {mayAuthor && <p className="mb-2 max-w-prose text-sm">{t('pipelines.canvasHint')}</p>}
                    <PipelineCanvas {...draft} open={open} onOpen={setOpen} />
                    {opened && (
                        <div className="mb-4">
                            <PipelineNode
                                key={opened.name}
                                {...draft}
                                node={opened}
                                services={services}
                                onRenamed={setOpen}
                            />
                            {mayAuthor && <RemoveButton {...draft} name={opened.name} open={open} onOpen={setOpen} />}
                        </div>
                    )}
                </>
            )}
            {view === 'list' && <PipelineList {...draft} services={services} open={open} onOpen={setOpen} />}
            {mayAuthor && (
                <div className="mb-4 flex flex-wrap gap-2">
                    <ActionButton
                        uiId="bi.pipeline.check"
                        label={t('pipelines.check')}
                        className={secondary}
                        onPress={() =>
                            void run(async () => {
                                if (await check()) setOutcome({ kind: 'done', text: t('pipelines.valid') });
                            })
                        }
                    />
                    <ActionButton
                        uiId={pipeline?.gitLinked ? 'bi.pipeline.propose' : 'bi.pipeline.save'}
                        label={t(pipeline?.gitLinked ? 'pipelines.propose' : 'pipelines.save')}
                        className={`${primaryAction} px-4 py-2`}
                        onPress={() => void save()}
                    />
                </div>
            )}
            <Report outcome={outcome} busy={busy} />
        </Page>
    );
}

PipelineEditor.layout = (page: ReactNode) => <Shell>{page}</Shell>;
