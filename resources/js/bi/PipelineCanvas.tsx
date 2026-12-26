import { useRef, useState, type PointerEvent } from 'react';

import { t } from '../i18n';
import { ActionButton } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { LAYERS, columnX, connect, indexAt, layout, moveNode, nodeAt, type Box } from './pipeline';
import type { DraftProps } from './PipelineNode';

/** Room above the columns for their names. */
const HEAD = 24;
/** Movement below this is a press, not a drag. */
const SLACK = 4;

/** A name that fits its box; the button is named and titled in full. */
const shortened = (name: string) => (name.length > MOST ? `${name.slice(0, MOST - 1)}…` : name);
const MOST = 27;

interface Drag {
    kind: 'connect' | 'move';
    name: string;
    from: { x: number; y: number };
    to: { x: number; y: number };
}

interface Props extends DraftProps {
    open: string | null;
    onOpen: (name: string | null) => void;
}

/**
 * The canvas (PIPE-02): columns, nodes and edges as SVG from `layout`, no coordinate is stored. The mouse connects
 * and moves; every node is a button, and its fields do the same without a drag (WCAG 2.5.7).
 */
export default function PipelineCanvas({ spec, locked, open, onChange, onOpen }: Props) {
    const svg = useRef<SVGSVGElement>(null);
    const [drag, setDrag] = useState<Drag | null>(null);
    /** A press that ended a drag is no press on the node under it. */
    const dragged = useRef(false);
    const drawn = layout(spec);

    const point = (event: PointerEvent) => {
        const matrix = svg.current?.getScreenCTM();
        if (!matrix) return { x: 0, y: 0 };
        const { x, y } = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
        return { x, y };
    };
    const begin = (kind: Drag['kind'], name: string) => (event: PointerEvent) => {
        dragged.current = false;
        if (locked !== null || event.button !== 0) return;
        event.stopPropagation();
        const at = point(event);
        setDrag({ kind, name, from: at, to: at });
    };
    const far = ({ from, to }: Drag) => Math.hypot(to.x - from.x, to.y - from.y) > SLACK;
    const drop = () => {
        if (drag && far(drag)) {
            dragged.current = true;
            // The click of this drag comes at once, if at all; the next press is a new one.
            setTimeout(() => (dragged.current = false));
            if (drag.kind === 'connect') {
                const target = nodeAt(drawn, drag.to.x, drag.to.y);
                if (target !== null) onChange(connect(spec, drag.name, target));
            } else {
                const box = drawn.nodes.find((each) => each.name === drag.name)!;
                const centre = box.y + box.height / 2 + drag.to.y - drag.from.y;
                onChange(moveNode(spec, drag.name, indexAt(drawn, drag.name, centre)));
            }
        }
        setDrag(null);
    };
    const shift = (box: Box) => (drag?.kind === 'move' && drag.name === box.name ? drag.to.y - drag.from.y : 0);

    return (
        <svg
            ref={svg}
            role="group"
            aria-label={t('pipelines.canvas')}
            viewBox={`0 ${-HEAD} ${drawn.width} ${drawn.height + HEAD}`}
            className="mb-4 w-full rounded-md border border-zinc-300 text-zinc-600 dark:border-zinc-600 dark:text-zinc-400"
            onPointerMove={(event) => drag && setDrag({ ...drag, to: point(event) })}
            onPointerUp={drop}
            onPointerLeave={() => setDrag(null)}
            onPointerCancel={() => setDrag(null)}
        >
            {LAYERS.map((layer) => (
                <text key={layer} x={columnX(layer)} y={-6} fill="currentColor" fontSize={14}>
                    {t(`pipelines.layers.${layer}`)}
                </text>
            ))}
            {drawn.edges.map((edge) => (
                <path
                    key={`${edge.from}>${edge.to}`}
                    data-edge={`${edge.from}>${edge.to}`}
                    d={edge.path}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth={open === edge.from || open === edge.to ? 3 : 1.5}
                />
            ))}
            {drawn.nodes.map((box) => (
                <g key={box.name} data-node={box.name} onPointerDown={begin('move', box.name)}>
                    <foreignObject x={box.x} y={box.y + shift(box)} width={box.width} height={box.height}>
                        <ActionButton
                            uiId={`bi.pipeline.node:${uiKey(box.name)}`}
                            label={t('pipelines.openNode', { name: box.name })}
                            title={box.name}
                            expanded={open === box.name}
                            className={`h-full w-full rounded-md border border-zinc-300 px-2 font-mono text-xs text-zinc-900 dark:border-zinc-600 dark:text-zinc-100 ${
                                open === box.name ? 'bg-zinc-200 dark:bg-zinc-700' : 'bg-white dark:bg-zinc-900'
                            }`}
                            onPress={() => {
                                if (!dragged.current) onOpen(open === box.name ? null : box.name);
                            }}
                        >
                            {shortened(box.name)}
                        </ActionButton>
                    </foreignObject>
                    {locked === null && (
                        <circle
                            data-port={box.name}
                            cx={box.x + box.width}
                            cy={box.y + shift(box) + box.height / 2}
                            r={7}
                            fill="currentColor"
                            onPointerDown={begin('connect', box.name)}
                        />
                    )}
                </g>
            ))}
            {drag?.kind === 'connect' && (
                <path
                    d={`M ${drag.from.x} ${drag.from.y} L ${drag.to.x} ${drag.to.y}`}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth={2}
                    strokeDasharray="6 4"
                    pointerEvents="none"
                />
            )}
        </svg>
    );
}
