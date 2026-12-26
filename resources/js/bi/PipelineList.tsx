import { t } from '../i18n';
import { ActionButton } from '../ui/controls';
import Icon from '../ui/Icon';
import { uiKey } from '../ui/registry';
import { focusNext } from './focus';
import { LAYERS, column, layerOf, moveNode, removeNode, type Layer } from './pipeline';
import PipelineNode, { type DraftProps } from './PipelineNode';
import { pressable } from './pipelineStyles';

interface Props extends DraftProps {
    services: string[];
    open: string | null;
    onOpen: (name: string | null) => void;
}

function Column({ layer, ...props }: Props & { layer: Layer }) {
    const { spec, locked, open, onChange, onOpen } = props;
    const nodes = column(spec, layer);
    const move = (name: string, index: number) => {
        onChange(moveNode(spec, name, index));
        // At the end of the column the pressed button turns off: the focus goes to the one back.
        const back = index === 0 ? 'down' : index === nodes.length - 1 ? 'up' : null;
        if (back) focusNext(`bi.pipeline.${back}:${uiKey(name)}`);
    };
    if (nodes.length === 0) return <p className="text-sm">{t('pipelines.emptyLayer')}</p>;
    return (
        <ol className="space-y-2">
            {nodes.map((node, index) => (
                <li key={node.name}>
                    <div className="flex flex-wrap items-center gap-2">
                        <ActionButton
                            uiId={`bi.pipeline.node:${uiKey(node.name)}`}
                            label={t('pipelines.openNode', { name: node.name })}
                            expanded={open === node.name}
                            className={`${pressable(open === node.name)} font-mono`}
                            onPress={() => onOpen(open === node.name ? null : node.name)}
                        >
                            {node.name}
                        </ActionButton>
                        {locked === null && (
                            <>
                                <ActionButton
                                    uiId={`bi.pipeline.up:${uiKey(node.name)}`}
                                    label={t('pipelines.moveUp', { name: node.name })}
                                    disabledReason={index === 0 ? t('pipelines.first') : null}
                                    className={pressable(false)}
                                    onPress={() => move(node.name, index - 1)}
                                >
                                    <Icon name="up" />
                                </ActionButton>
                                <ActionButton
                                    uiId={`bi.pipeline.down:${uiKey(node.name)}`}
                                    label={t('pipelines.moveDown', { name: node.name })}
                                    disabledReason={index === nodes.length - 1 ? t('pipelines.last') : null}
                                    className={pressable(false)}
                                    onPress={() => move(node.name, index + 1)}
                                >
                                    <Icon name="down" />
                                </ActionButton>
                                <RemoveButton {...props} name={node.name} />
                            </>
                        )}
                    </div>
                    {open === node.name && <PipelineNode {...props} node={node} onRenamed={onOpen} />}
                </li>
            ))}
        </ol>
    );
}

/** Deletes a node; its readers lose the input and keep their query. The focus goes to its neighbour. */
export function RemoveButton({ spec, name, open, onChange, onOpen }: Omit<Props, 'services'> & { name: string }) {
    const remove = () => {
        onChange(removeNode(spec, name));
        if (open === name) onOpen(null);
        const layer = layerOf(spec.nodes.find((node) => node.name === name)!);
        const own = column(spec, layer).map((node) => node.name);
        const at = own.indexOf(name);
        const next = own[at + 1] ?? own[at - 1];
        focusNext(next === undefined ? `bi.pipeline.add:${layer}` : `bi.pipeline.node:${uiKey(next)}`);
    };
    return (
        <ActionButton
            uiId={`bi.pipeline.remove:${uiKey(name)}`}
            label={t('pipelines.removeNode', { name })}
            className={pressable(false)}
            onPress={remove}
        />
    );
}

/** The list (PIPE-12): the nodes by layer with every action of the canvas, for keyboard, screen reader and phone. */
export default function PipelineList(props: Props) {
    return (
        <div className="mb-4 space-y-4">
            {LAYERS.map((layer) => (
                <section key={layer} aria-label={t(`pipelines.layers.${layer}`)}>
                    <h2 className="mb-2 text-lg font-semibold">{t(`pipelines.layers.${layer}`)}</h2>
                    <Column {...props} layer={layer} />
                </section>
            ))}
        </div>
    );
}
