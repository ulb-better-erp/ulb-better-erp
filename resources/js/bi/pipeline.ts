/**
 * The draft of the pipeline editor (issue 422, okf/architecture/bi-pipeline-editor.md): the spec `ulb-pipeline/1`
 * and every change the canvas and the list make to it. Pure functions: a change returns a new spec. The rules of
 * the format live on the server (`crates/pipeline`); here is only what a view must know to offer an action.
 */

export type Layer = 'bronze' | 'silver' | 'gold';
export const LAYERS: readonly Layer[] = ['bronze', 'silver', 'gold'];

interface Shared {
    name: string;
    doc: string;
    inputs: string[];
}
export type PipeNode =
    | (Shared & { kind: 'source'; api: string; services: string[] })
    | (Shared & { kind: 'sql'; layer: Layer; sql: string })
    | (Shared & { kind: 'python'; layer: Layer; code: string });

export interface Pipeline {
    format: 'ulb-pipeline/1';
    key: string;
    title: string;
    schedule: string | null;
    doc: string;
    /** In file order, which is the order within a layer's column. */
    nodes: PipeNode[];
}

/** The longest name Postgres keeps for a table. */
const MAX_NAME = 63;

export function emptyPipeline(): Pipeline {
    return { format: 'ulb-pipeline/1', key: '', title: '', schedule: null, doc: '', nodes: [] };
}

export function layerOf(node: PipeNode): Layer {
    return node.kind === 'source' ? 'bronze' : node.layer;
}

/** The layer a name starts with, also of a node of another pipeline; null for any other text. */
function layerOfName(name: string): Layer | null {
    return LAYERS.find((layer) => new RegExp(`^${layer}_[a-z][a-z0-9_]*$`).test(name)) ?? null;
}

export function column(spec: Pipeline, layer: Layer): PipeNode[] {
    return spec.nodes.filter((node) => layerOf(node) === layer);
}

function find(spec: Pipeline, name: string): PipeNode | undefined {
    return spec.nodes.find((node) => node.name === name);
}

/** The spec with node `name` replaced by what `change` makes of it. */
function changed(spec: Pipeline, name: string, change: (node: PipeNode) => PipeNode): Pipeline {
    return { ...spec, nodes: spec.nodes.map((node) => (node.name === name ? change(node) : node)) };
}

/** `text` with the whole word `from` as `to`; node names hold only letters, digits and `_`. */
const reworded = (text: string, from: string, to: string) => text.replaceAll(new RegExp(`\\b${from}\\b`, 'g'), to);

/**
 * The names of nodes the code of a Python node mentions without reading them: it would fail when it runs. A name the
 * code itself gives a value (`silver_rows = ...`, `for silver_row in ...`) is its own.
 */
export function unread(node: PipeNode): string[] {
    if (node.kind !== 'python') return [];
    const named = node.code.match(/\b(?:bronze|silver|gold)_[a-z][a-z0-9_]*\b/g) ?? [];
    const own = (name: string) =>
        new RegExp(`\\b${name}\\s*=(?!=)|\\bfor\\s[^:]*?\\b${name}\\b[^:]*?\\sin\\b`).test(node.code);
    return [...new Set(named)].filter((name) => !node.inputs.includes(name) && !own(name));
}

const selectAll = (input: string) => `SELECT *\nFROM {${input}}`;

/**
 * A new node at the end of the file, with a free name. `reads` is the node that is open: a new SQL or Python node
 * starts from it when it is still there and may be read, so the draft stays valid while it grows.
 */
export function addNode(
    spec: Pipeline,
    layer: Layer,
    reads: string | null,
    python = false,
): { spec: Pipeline; name: string } {
    const input = reads !== null && find(spec, reads) ? reads : null;
    let name = `${layer}_neu`;
    for (let count = 2; find(spec, name); count += 1) name = `${layer}_neu_${count}`;
    const shared = { name, doc: '', inputs: [] };
    const node: PipeNode =
        layer === 'bronze'
            ? { ...shared, kind: 'source', api: '', services: [] }
            : python
              ? { ...shared, kind: 'python', layer, code: `return ${input ?? '[]'}` }
              : { ...shared, kind: 'sql', layer, sql: '' };
    const added = { ...spec, nodes: [...spec.nodes, node] };
    if (input !== null && canRead(added, name, input)) return { spec: connect(added, input, name), name };
    return { spec: node.kind === 'python' ? updateNode(added, name, { code: 'return []' }) : added, name };
}

/** Without node `name`, also as an input; the queries of its readers stay as written. */
export function removeNode(spec: Pipeline, name: string): Pipeline {
    return {
        ...spec,
        nodes: spec.nodes
            .filter((node) => node.name !== name)
            .map((node) => ({ ...node, inputs: node.inputs.filter((input) => input !== name) })),
    };
}

/** Renames a node, also in the inputs of its readers, the `{name}` of their queries and their Python code. */
export function renameNode(spec: Pipeline, from: string, to: string): Pipeline | 'taken' | 'wrong' {
    const node = find(spec, from);
    if (!node || to === from) return spec;
    if (layerOfName(to) !== layerOf(node) || to.length > MAX_NAME) return 'wrong';
    if (find(spec, to)) return 'taken';
    return {
        ...spec,
        nodes: spec.nodes.map((each) => {
            const own = each.name === from ? { ...each, name: to } : each;
            if (!own.inputs.includes(from)) return own;
            const inputs = own.inputs.map((input) => (input === from ? to : input));
            if (own.kind === 'python') return { ...own, inputs, code: reworded(own.code, from, to) };
            if (own.kind !== 'sql') return { ...own, inputs };
            return { ...own, inputs, sql: own.sql.replaceAll(`{${from}}`, `{${to}}`) };
        }),
    };
}

/** Moves a node to place `index` of its own column; no other node changes its order. */
export function moveNode(spec: Pipeline, name: string, index: number): Pipeline {
    const node = find(spec, name);
    if (!node) return spec;
    const own = column(spec, layerOf(node));
    const place = Math.min(Math.max(index, 0), own.length - 1);
    const before = own.indexOf(node);
    if (place === before) return spec;
    const target = own[place]!;
    const nodes = spec.nodes.filter((each) => each !== node);
    nodes.splice(nodes.indexOf(target) + (place > before ? 1 : 0), 0, node);
    return { ...spec, nodes };
}

/** Whether `from` reads `target`, directly or through other nodes of the file. */
function reaches(spec: Pipeline, from: string, target: string): boolean {
    const seen = new Set<string>();
    const open = [from];
    for (let name = open.pop(); name !== undefined; name = open.pop()) {
        if (name === target) return true;
        if (seen.has(name)) continue;
        seen.add(name);
        open.push(...(find(spec, name)?.inputs ?? []));
    }
    return false;
}

/**
 * Whether `reader` may read `input`: a node of its own or a lower layer, never in a circle. An input that is no node
 * of the file comes from another pipeline; its name tells the layer.
 */
export function canRead(spec: Pipeline, reader: string, input: string): boolean {
    const node = find(spec, reader);
    const layer = layerOfName(input);
    if (!node || node.kind === 'source' || layer === null) return false;
    return LAYERS.indexOf(layer) <= LAYERS.indexOf(layerOf(node)) && !reaches(spec, input, reader);
}

export function connect(spec: Pipeline, from: string, to: string): Pipeline {
    if (!canRead(spec, to, from) || find(spec, to)!.inputs.includes(from)) return spec;
    return changed(spec, to, (node) => {
        const inputs = [...node.inputs, from];
        return node.kind === 'sql' && node.sql === '' ? { ...node, inputs, sql: selectAll(from) } : { ...node, inputs };
    });
}

export function disconnect(spec: Pipeline, from: string, to: string): Pipeline {
    return changed(spec, to, (node) => ({ ...node, inputs: node.inputs.filter((input) => input !== from) }));
}

/** The fields of a node a view edits in place; name and inputs have functions of their own. */
export type NodePatch = Partial<{ doc: string; api: string; services: string[]; sql: string; code: string }>;

export function updateNode(spec: Pipeline, name: string, patch: NodePatch): Pipeline {
    return changed(spec, name, (node) => ({ ...node, ...patch }) as PipeNode);
}

/** The inputs of `node` that other pipelines write. */
export function externalInputs(spec: Pipeline, node: PipeNode): string[] {
    return node.inputs.filter((input) => !find(spec, input));
}

export interface Box {
    name: string;
    layer: Layer;
    x: number;
    y: number;
    width: number;
    height: number;
}
export interface Edge {
    from: string;
    to: string;
    path: string;
}
export interface Layout {
    width: number;
    height: number;
    nodes: Box[];
    edges: Edge[];
}

const BOX = { width: 220, height: 40 };
const GAP = { x: 60, y: 20 };
const MARGIN = 10;
const PITCH = BOX.height + GAP.y;

/** Where the column of `layer` starts. */
export function columnX(layer: Layer): number {
    return MARGIN + LAYERS.indexOf(layer) * (BOX.width + GAP.x);
}

/** The curve from the right side of `from` to the left side of `to`; within a column it leaves and enters aside. */
function curve(from: Box, to: Box): string {
    const start = { x: from.x + from.width, y: from.y + from.height / 2 };
    const end = { x: to.x, y: to.y + to.height / 2 };
    if (from.layer === to.layer) end.x = to.x + to.width;
    const pull = GAP.x / 2;
    const back = from.layer === to.layer ? end.x + pull : end.x - pull;
    return `M ${start.x} ${start.y} C ${start.x + pull} ${start.y} ${back} ${end.y} ${end.x} ${end.y}`;
}

/** Three columns in file order: the same spec always looks the same, and no coordinate is stored. */
export function layout(spec: Pipeline): Layout {
    const nodes = LAYERS.flatMap((layer) =>
        column(spec, layer).map((node, index): Box => ({
            name: node.name,
            layer,
            x: columnX(layer),
            y: MARGIN + index * PITCH,
            ...BOX,
        })),
    );
    const boxes = new Map(nodes.map((box) => [box.name, box]));
    const edges = spec.nodes.flatMap((node) =>
        node.inputs.flatMap((input): Edge[] => {
            const from = boxes.get(input);
            return from ? [{ from: input, to: node.name, path: curve(from, boxes.get(node.name)!) }] : [];
        }),
    );
    const rows = Math.max(1, ...LAYERS.map((layer) => column(spec, layer).length));
    return {
        // Room at the right for the curves inside the gold column.
        width: columnX('gold') + BOX.width + GAP.x / 2 + MARGIN,
        height: 2 * MARGIN + rows * PITCH - GAP.y,
        nodes,
        edges,
    };
}

export function nodeAt(drawn: Layout, x: number, y: number): string | null {
    const hit = drawn.nodes.find(
        (box) => x >= box.x && x <= box.x + box.width && y >= box.y && y <= box.y + box.height,
    );
    return hit?.name ?? null;
}

/** The place in its column a node takes when its centre is let go at `y`: after every node whose centre it passed. */
export function indexAt(drawn: Layout, name: string, y: number): number {
    const own = drawn.nodes.find((box) => box.name === name);
    if (!own) return 0;
    const centre = (box: Box) => box.y + box.height / 2;
    return drawn.nodes.filter((box) => box.layer === own.layer && box !== own && centre(box) < y).length;
}
