import { useState } from 'react';

import { t } from '../i18n';
import { ActionButton, Field, FieldError } from '../ui/controls';
import { clearSent } from '../ui/fields';
import { uiKey } from '../ui/registry';
import { focusNext } from './focus';
import LabelledArea from './LabelledArea';
import {
    canRead,
    connect,
    disconnect,
    externalInputs,
    layerOf,
    renameNode,
    unread,
    updateNode,
    type PipeNode,
    type Pipeline,
} from './pipeline';
import { field, pressable, secondary } from './pipelineStyles';

/** What every part of the editor gets: the draft, how to change it, and why it may not be changed, if so. */
export interface DraftProps {
    spec: Pipeline;
    onChange: (spec: Pipeline) => void;
    /** Why nothing may be changed; null for an author. */
    locked: string | null;
}

interface Props extends DraftProps {
    node: PipeNode;
    /** The catalog services within the author's clearance. */
    services: string[];
    onRenamed: (name: string) => void;
}

/** Most services shown at once; more are found by the filter. */
const SHOWN_SERVICES = 12;

function Name({ spec, node, locked, onChange, onRenamed }: Omit<Props, 'services'>) {
    const [name, setName] = useState(node.name);
    const [error, setError] = useState<string | null>(null);
    return (
        <div className="flex flex-wrap items-end gap-2">
            <label className="block text-sm">
                {t('pipelines.nodeName')}
                <Field
                    uiId="bi.pipeline.nodeName"
                    label={t('pipelines.nodeName')}
                    labelled
                    value={name}
                    maxLength={63}
                    readOnly={locked !== null}
                    error={error}
                    errorId="pipeline-node-name-error"
                    onChange={(event) => {
                        setName(event.target.value);
                        setError(null);
                    }}
                    className={field}
                />
            </label>
            {locked === null && (
                <ActionButton
                    uiId="bi.pipeline.rename"
                    label={t('pipelines.rename')}
                    className={secondary}
                    onPress={() => {
                        const next = renameNode(spec, node.name, name);
                        if (next === 'taken') setError(t('pipelines.nameTaken'));
                        else if (next === 'wrong') setError(t('pipelines.nameWrong', { layer: layerOf(node) }));
                        else {
                            onChange(next);
                            onRenamed(name);
                            focusNext(`bi.pipeline.node:${uiKey(name)}`);
                        }
                    }}
                />
            )}
            <FieldError id="pipeline-node-name-error" error={error} />
        </div>
    );
}

function Inputs({ spec, node, locked, onChange }: DraftProps & { node: PipeNode }) {
    const [external, setExternal] = useState('');
    const [error, setError] = useState<string | null>(null);
    const own = spec.nodes
        .map((each) => each.name)
        .filter((name) => node.inputs.includes(name) || canRead(spec, node.name, name));
    const choices = [...own, ...externalInputs(spec, node)];
    return (
        <fieldset>
            <legend className="text-sm">{t('pipelines.inputs')}</legend>
            {choices.length === 0 && <p className="text-sm">{t('pipelines.noInputs')}</p>}
            <div className="flex flex-wrap gap-2">
                {choices.map((name) => {
                    const on = node.inputs.includes(name);
                    return (
                        <ActionButton
                            key={name}
                            uiId={`bi.pipeline.reads:${uiKey(name)}`}
                            label={t('pipelines.reads', { name })}
                            checked={on}
                            disabledReason={locked}
                            className={pressable(on)}
                            onPress={() => onChange((on ? disconnect : connect)(spec, name, node.name))}
                        />
                    );
                })}
            </div>
            {locked === null && (
                <div className="mt-2 flex flex-wrap items-end gap-2">
                    <label className="block text-sm">
                        {t('pipelines.external')}
                        <Field
                            uiId="bi.pipeline.external"
                            label={t('pipelines.external')}
                            labelled
                            value={external}
                            maxLength={63}
                            error={error}
                            errorId="pipeline-external-error"
                            onChange={(event) => {
                                setExternal(event.target.value);
                                setError(null);
                            }}
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="bi.pipeline.addExternal"
                        label={t('pipelines.addExternal')}
                        className={secondary}
                        onPress={() => {
                            if (!canRead(spec, node.name, external)) return setError(t('pipelines.externalWrong'));
                            onChange(connect(spec, external, node.name));
                            setExternal(clearSent(external));
                        }}
                    />
                    <FieldError id="pipeline-external-error" error={error} />
                </div>
            )}
        </fieldset>
    );
}

function Services({
    chosen,
    services,
    locked,
    onChange,
}: {
    chosen: string[];
    services: string[];
    locked: string | null;
    onChange: (chosen: string[]) => void;
}) {
    const [filter, setFilter] = useState('');
    // Chosen ones stay in sight, also one the catalog no longer offers.
    const others = services.filter((service) => !chosen.includes(service));
    const found = others.filter((service) => service.includes(filter.trim().toLowerCase()));
    const shown = [...chosen, ...found.slice(0, SHOWN_SERVICES)];
    const more = found.length - SHOWN_SERVICES;
    return (
        <fieldset>
            <legend className="text-sm">{t('pipelines.services')}</legend>
            {locked === null && others.length > SHOWN_SERVICES && (
                <label className="mb-2 block text-sm">
                    {t('pipelines.filterServices')}
                    <Field
                        uiId="bi.pipeline.filterServices"
                        label={t('pipelines.filterServices')}
                        labelled
                        type="search"
                        value={filter}
                        onChange={(event) => setFilter(event.target.value)}
                        className={field}
                    />
                </label>
            )}
            {locked === null && services.length === 0 && <p className="text-sm">{t('pipelines.noServices')}</p>}
            <div className="flex flex-wrap gap-2">
                {shown.map((service) => {
                    const on = chosen.includes(service);
                    return (
                        <ActionButton
                            key={service}
                            uiId={`bi.pipeline.service:${uiKey(service)}`}
                            label={t('pipelines.service', { service })}
                            checked={on}
                            disabledReason={locked}
                            className={pressable(on)}
                            onPress={() =>
                                onChange(on ? chosen.filter((each) => each !== service) : [...chosen, service])
                            }
                        />
                    );
                })}
            </div>
            {locked === null && more > 0 && (
                <p className="text-sm">{t('pipelines.moreServices', { count: String(more) })}</p>
            )}
        </fieldset>
    );
}

/** The fields of one node: the same below the canvas and in the list, so both can do everything (PIPE-12). */
export default function PipelineNode({ spec, node, services, locked, onChange, onRenamed }: Props) {
    const readOnly = locked !== null;
    const patch = (part: Parameters<typeof updateNode>[2]) => onChange(updateNode(spec, node.name, part));
    return (
        <section aria-label={t('pipelines.node', { name: node.name })} className="space-y-4 py-2">
            <Name {...{ spec, node, locked, onChange, onRenamed }} />
            <LabelledArea
                uiId="bi.pipeline.nodeDoc"
                text="pipelines.nodeDoc"
                rows={2}
                value={node.doc}
                readOnly={readOnly}
                onChange={(doc) => patch({ doc })}
            />
            {node.kind === 'source' && (
                <>
                    <label className="block text-sm">
                        {t('pipelines.api')}
                        <Field
                            uiId="bi.pipeline.api"
                            label={t('pipelines.api')}
                            labelled
                            value={node.api}
                            maxLength={120}
                            readOnly={readOnly}
                            onChange={(event) => patch({ api: event.target.value })}
                            className={field}
                        />
                    </label>
                    <Services
                        chosen={node.services}
                        services={services}
                        locked={locked}
                        onChange={(chosen) => patch({ services: chosen })}
                    />
                </>
            )}
            {node.kind !== 'source' && <Inputs {...{ spec, node, locked, onChange }} />}
            {node.kind === 'sql' && (
                <LabelledArea
                    uiId="bi.pipeline.sql"
                    text="pipelines.sql"
                    rows={10}
                    mono
                    value={node.sql}
                    readOnly={readOnly}
                    onChange={(sql) => patch({ sql })}
                />
            )}
            {unread(node).length > 0 && (
                <p className="text-sm">{t('pipelines.unread', { names: unread(node).join(', ') })}</p>
            )}
            {node.kind === 'python' && (
                <LabelledArea
                    uiId="bi.pipeline.python"
                    text="pipelines.python"
                    rows={10}
                    mono
                    value={node.code}
                    readOnly={readOnly}
                    onChange={(code) => patch({ code })}
                />
            )}
        </section>
    );
}
