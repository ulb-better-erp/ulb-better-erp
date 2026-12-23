import { describe, expect, it } from 'vitest';

import {
    LAYERS,
    addNode,
    canRead,
    column,
    connect,
    disconnect,
    emptyPipeline,
    externalInputs,
    indexAt,
    layerOf,
    layout,
    moveNode,
    nodeAt,
    removeNode,
    renameNode,
    unread,
    updateNode,
    type Layer,
    type PipeNode,
    type Pipeline,
} from './pipeline';

// The functions behind the canvas and the list of the node editor (issue 422). Every spec handed in is frozen, so a
// function that changed its input would throw. The generated pipelines come from fixed seeds.

function frozen<T>(value: T): T {
    if (typeof value === 'object' && value !== null && !Object.isFrozen(value)) {
        Object.freeze(value);
        Object.values(value).forEach(frozen);
    }
    return value;
}

const source = (name: string): PipeNode => ({
    name,
    doc: '',
    inputs: [],
    kind: 'source',
    api: `/api/catalog/component/default/${name}`,
    services: [`component:default/${name}`],
});

const select = (inputs: string[]) => `SELECT 1\nFROM ${inputs.map((input) => `{${input}}`).join(', ')}`;

const sql = (name: string, inputs: string[], query = select(inputs)): PipeNode => ({
    name,
    doc: 'Zeilen.',
    inputs,
    kind: 'sql',
    layer: name.startsWith('gold_') ? 'gold' : 'silver',
    sql: query,
});

const python = (name: string, inputs: string[]): PipeNode => ({
    name,
    doc: '',
    inputs,
    kind: 'python',
    layer: name.startsWith('gold_') ? 'gold' : 'silver',
    code: `return [*${inputs.join(', *')}]`,
});

const pipeline = (...nodes: PipeNode[]): Pipeline =>
    frozen({ format: 'ulb-pipeline/1', key: 'demo', title: 'Demo', schedule: '@daily', doc: 'Demo.', nodes });

const names = (nodes: { name: string }[]) => nodes.map((node) => node.name);
const node = (spec: Pipeline, name: string) => spec.nodes.find((candidate) => candidate.name === name)!;
const sqlOf = (spec: Pipeline, name: string) => (node(spec, name) as Extract<PipeNode, { kind: 'sql' }>).sql;

/** The demo pipeline's shape: bronze_a → silver_a → gold_a. */
const demo = () => pipeline(source('bronze_a'), sql('silver_a', ['bronze_a']), sql('gold_a', ['silver_a']));

/** Numbers from 0 to below `bound`, the same for the same seed (mulberry32). */
function dice(seed: number): (bound: number) => number {
    let state = seed + 1;
    return (bound) => {
        state = (state + 0x6d2b79f5) | 0;
        let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
        mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
        return ((mixed ^ (mixed >>> 14)) >>> 0) % bound;
    };
}

/** A valid pipeline without a cycle: up to eight nodes a layer, their order in the file mixed. */
function generated(seed: number): Pipeline {
    const roll = dice(seed);
    const nodes: PipeNode[] = [];
    for (const layer of LAYERS) {
        const count = roll(9);
        for (let index = 0; index < count; index += 1) {
            const name = `${layer}_n${index}`;
            if (layer === 'bronze') {
                nodes.push(source(name));
                continue;
            }
            const inputs = names(nodes).filter(() => roll(3) === 0);
            if (inputs.length === 0) inputs.push(`silver_fremd${roll(3)}`);
            nodes.push(roll(4) === 0 ? python(name, inputs) : sql(name, inputs));
        }
    }
    for (let last = nodes.length - 1; last > 0; last -= 1) {
        const other = roll(last + 1);
        [nodes[last], nodes[other]] = [nodes[other]!, nodes[last]!];
    }
    return pipeline(...nodes);
}

const SEEDS = Array.from({ length: 80 }, (_, seed) => seed);

/** Whether a node reads itself, directly or through others. */
function hasCycle(spec: Pipeline): boolean {
    const reaches = (from: string, target: string, seen: Set<string>): boolean =>
        (node(spec, from)?.inputs ?? []).some((input) => {
            if (input === target) return true;
            if (seen.has(input)) return false;
            seen.add(input);
            return reaches(input, target, seen);
        });
    return spec.nodes.some(({ name }) => reaches(name, name, new Set()));
}

describe('a pipeline and its columns', () => {
    it('starts empty', () => {
        expect(emptyPipeline()).toEqual({
            format: 'ulb-pipeline/1',
            key: '',
            title: '',
            schedule: null,
            doc: '',
            nodes: [],
        });
        expect(LAYERS).toEqual(['bronze', 'silver', 'gold']);
    });

    it('knows the layer of every kind of node', () => {
        expect(layerOf(source('bronze_a'))).toBe('bronze');
        expect(layerOf(sql('silver_a', []))).toBe('silver');
        expect(layerOf(python('gold_a', []))).toBe('gold');
    });

    it('shows a column in file order', () => {
        const spec = pipeline(sql('gold_b', []), source('bronze_b'), sql('gold_a', []), source('bronze_a'));
        expect(names(column(spec, 'bronze'))).toEqual(['bronze_b', 'bronze_a']);
        expect(names(column(spec, 'silver'))).toEqual([]);
        expect(names(column(spec, 'gold'))).toEqual(['gold_b', 'gold_a']);
    });
});

describe('adding and removing nodes', () => {
    it('adds an empty source at the end, whatever node is open', () => {
        const { spec, name } = addNode(demo(), 'bronze', 'silver_a');
        expect(name).toBe('bronze_neu');
        expect(names(spec.nodes)).toEqual(['bronze_a', 'silver_a', 'gold_a', 'bronze_neu']);
        expect(node(spec, name)).toEqual({ name, doc: '', inputs: [], kind: 'source', api: '', services: [] });
    });

    it('starts an SQL node from the node that is open', () => {
        const { spec, name } = addNode(demo(), 'silver', 'bronze_a');
        expect(node(spec, name)).toEqual({
            name: 'silver_neu',
            doc: '',
            inputs: ['bronze_a'],
            kind: 'sql',
            layer: 'silver',
            sql: 'SELECT *\nFROM {bronze_a}',
        });
    });

    it.each([
        ['no node is open', null],
        ['the open node is of a higher layer', 'gold_a'],
        ['the open node is no longer in the draft', 'bronze_weg'],
    ])('starts an SQL node empty when %s', (_, reads) => {
        const { spec, name } = addNode(demo(), 'silver', reads);
        expect(node(spec, name)).toMatchObject({ inputs: [], sql: '' });
    });

    it('starts a Python node with code that returns its rows', () => {
        const reading = addNode(demo(), 'gold', 'silver_a', true);
        expect(node(reading.spec, reading.name)).toEqual({
            name: 'gold_neu',
            doc: '',
            inputs: ['silver_a'],
            kind: 'python',
            layer: 'gold',
            code: 'return silver_a',
        });
        const alone = addNode(demo(), 'silver', null, true);
        expect(node(alone.spec, alone.name)).toMatchObject({ kind: 'python', inputs: [], code: 'return []' });
    });

    it('starts a Python node without input when the open node is no longer in the draft', () => {
        const { spec, name } = addNode(demo(), 'gold', 'silver_weg', true);
        expect(node(spec, name)).toMatchObject({ inputs: [], code: 'return []' });
    });

    it('names what Python code mentions without reading it', () => {
        const code = 'return [*bronze_a, *silver_a, *silver_a_x, *bronze_a] # mysilver_b gold gold_';
        const reader: PipeNode = { ...(python('gold_x', ['silver_a']) as PipeNode & { kind: 'python' }), code };
        expect(unread(reader)).toEqual(['bronze_a', 'silver_a_x']);
        expect(unread(python('gold_x', ['bronze_a', 'silver_a']))).toEqual([]);
        const written =
            'silver_rows = [silver_row for silver_row in silver_a]\nreturn silver_rows if gold_b == 1 else []';
        expect(unread({ ...reader, code: written } as PipeNode)).toEqual(['gold_b']);
        expect(unread(sql('gold_x', [], 'SELECT silver_a'))).toEqual([]);
        const spec = pipeline(source('bronze_a'), python('gold_x', ['bronze_a']));
        expect(unread(node(removeNode(spec, 'bronze_a'), 'gold_x')!)).toEqual(['bronze_a']);
    });

    it('gives each new node a free name', () => {
        let spec = demo();
        const given: string[] = [];
        for (let count = 0; count < 3; count += 1) {
            const added = addNode(spec, 'gold', null);
            given.push(added.name);
            spec = frozen(added.spec);
        }
        expect(given).toEqual(['gold_neu', 'gold_neu_2', 'gold_neu_3']);
        expect(addNode(frozen(removeNode(spec, 'gold_neu_2')), 'gold', null).name).toBe('gold_neu_2');
    });

    it('removes a node from its readers and leaves their queries as written', () => {
        const spec = pipeline(source('bronze_a'), source('bronze_b'), sql('silver_a', ['bronze_a', 'bronze_b']));
        const next = removeNode(spec, 'bronze_a');
        expect(names(next.nodes)).toEqual(['bronze_b', 'silver_a']);
        expect(node(next, 'silver_a').inputs).toEqual(['bronze_b']);
        expect(sqlOf(next, 'silver_a')).toBe(sqlOf(spec, 'silver_a'));
    });
});

describe('renaming a node', () => {
    it('renames it for its readers and in their queries, and nothing else', () => {
        const query = "SELECT 'bronze_a' AS x, bronze_a.id\nFROM {bronze_a} AS bronze_a, {bronze_ab}, {bronze_a}";
        const spec = pipeline(
            source('bronze_a'),
            source('bronze_ab'),
            sql('silver_a', ['bronze_a', 'bronze_ab'], query),
            sql('silver_b', ['bronze_ab']),
        );
        const next = renameNode(spec, 'bronze_a', 'bronze_tickets') as Pipeline;
        expect(names(next.nodes)).toEqual(['bronze_tickets', 'bronze_ab', 'silver_a', 'silver_b']);
        expect(node(next, 'silver_a').inputs).toEqual(['bronze_tickets', 'bronze_ab']);
        expect(sqlOf(next, 'silver_a')).toBe(
            "SELECT 'bronze_a' AS x, bronze_a.id\nFROM {bronze_tickets} AS bronze_a, {bronze_ab}, {bronze_tickets}",
        );
        expect(node(next, 'silver_b')).toEqual(node(spec, 'silver_b'));
        expect(node(next, 'bronze_tickets')).toEqual({ ...node(spec, 'bronze_a'), name: 'bronze_tickets' });
    });

    it('refuses a name that is taken', () => {
        const spec = pipeline(sql('silver_a', []), sql('silver_b', []));
        expect(renameNode(spec, 'silver_a', 'silver_b')).toBe('taken');
    });

    it.each([
        'gold_a',
        'silver_',
        'silver',
        'silver_1a',
        'silver__a',
        'silver_A',
        'silver_ä',
        'silver_a b',
        'silver_a\n',
        ' silver_a',
        `silver_${'a'.repeat(57)}`,
        '',
    ])('refuses the name %j', (name) => {
        expect(renameNode(pipeline(sql('silver_x', [])), 'silver_x', name)).toBe('wrong');
    });

    it('takes the longest name and the same name', () => {
        const longest = `silver_${'a'.repeat(56)}`;
        const spec = pipeline(sql('silver_x', []));
        expect(names((renameNode(spec, 'silver_x', longest) as Pipeline).nodes)).toEqual([longest]);
        expect(renameNode(spec, 'silver_x', 'silver_x')).toEqual(spec);
    });

    it.each(SEEDS)('is undone by renaming back (seed %i)', (seed) => {
        const spec = generated(seed);
        for (const { name } of spec.nodes) {
            const other = `${name}_anders`;
            const renamed = renameNode(spec, name, other) as Pipeline;
            expect(names(renamed.nodes)).toEqual(names(spec.nodes).map((each) => (each === name ? other : each)));
            expect(JSON.stringify(renamed.nodes.map(({ inputs }) => inputs))).not.toContain(`"${name}"`);
            // No reader keeps the old name as a word, in a query or in code.
            for (const reader of renamed.nodes) {
                const body = reader.kind === 'sql' ? reader.sql : reader.kind === 'python' ? reader.code : '';
                expect(body.match(new RegExp(`\\b${name}\\b`, 'g')) ?? []).toEqual([]);
            }
            expect(renameNode(frozen(renamed), other, name)).toEqual(spec);
        }
    });
});

describe('moving a node in its column', () => {
    it('moves up, down and to the ends', () => {
        const spec = pipeline(source('bronze_a'), sql('gold_x', []), source('bronze_b'), source('bronze_c'));
        const moved = (name: string, index: number) => names(column(moveNode(spec, name, index), 'bronze'));
        expect(moved('bronze_a', 1)).toEqual(['bronze_b', 'bronze_a', 'bronze_c']);
        expect(moved('bronze_c', 0)).toEqual(['bronze_c', 'bronze_a', 'bronze_b']);
        expect(moved('bronze_a', 99)).toEqual(['bronze_b', 'bronze_c', 'bronze_a']);
        expect(moved('bronze_c', -5)).toEqual(['bronze_c', 'bronze_a', 'bronze_b']);
    });

    it.each(SEEDS)('changes the place of no other node (seed %i)', (seed) => {
        const spec = generated(seed);
        const without = (nodes: PipeNode[], name: string) => nodes.filter((each) => each.name !== name);
        for (const moving of spec.nodes) {
            const own = names(column(spec, layerOf(moving)));
            expect(moveNode(spec, moving.name, own.indexOf(moving.name))).toEqual(spec);
            for (let index = -1; index <= own.length; index += 1) {
                const next = moveNode(spec, moving.name, index);
                expect(without(next.nodes, moving.name)).toEqual(without(spec.nodes, moving.name));
                const place = Math.min(Math.max(index, 0), own.length - 1);
                expect(column(next, layerOf(moving))[place]).toEqual(moving);
            }
        }
    });
});

describe('connecting nodes', () => {
    const spec = pipeline(
        source('bronze_a'),
        source('bronze_b'),
        sql('silver_a', ['bronze_a']),
        sql('silver_b', ['silver_a']),
        sql('gold_a', ['silver_b']),
        python('gold_p', ['silver_a']),
    );

    it.each([
        ['silver_a', 'bronze_b', true],
        ['gold_a', 'bronze_a', true],
        ['gold_p', 'gold_a', true],
        ['silver_b', 'silver_fremd', true],
        ['silver_b', 'bronze_fremd', true],
        ['silver_b', 'gold_fremd', false],
        ['silver_b', 'fremd', false],
        ['silver_b', 'gold_p', false],
        ['silver_a', 'silver_a', false],
        ['silver_a', 'silver_b', false],
        ['bronze_a', 'bronze_b', false],
        ['bronze_a', 'bronze_fremd', false],
    ])('%s reads %s: %s', (reader, input, allowed) => {
        expect(canRead(spec, reader, input)).toBe(allowed);
        if (!allowed) expect(connect(spec, input, reader)).toEqual(spec);
    });

    it('adds the input at the end and keeps a query that is written', () => {
        const next = connect(spec, 'bronze_b', 'silver_a');
        expect(node(next, 'silver_a')).toEqual({ ...node(spec, 'silver_a'), inputs: ['bronze_a', 'bronze_b'] });
        expect(connect(frozen(next), 'bronze_b', 'silver_a')).toEqual(next);
        expect(node(connect(spec, 'gold_a', 'gold_p'), 'gold_p')).toEqual({
            ...node(spec, 'gold_p'),
            inputs: ['silver_a', 'gold_a'],
        });
    });

    it('writes the first query of an empty node', () => {
        const added = addNode(spec, 'gold', null);
        const next = connect(frozen(added.spec), 'silver_a', added.name);
        expect(node(next, added.name)).toMatchObject({ inputs: ['silver_a'], sql: 'SELECT *\nFROM {silver_a}' });
    });

    it('disconnects and leaves the query as written', () => {
        const next = disconnect(spec, 'bronze_a', 'silver_a');
        expect(node(next, 'silver_a')).toEqual({ ...node(spec, 'silver_a'), inputs: [] });
        expect(disconnect(spec, 'bronze_b', 'silver_a')).toEqual(spec);
    });

    it.each(SEEDS)('never makes a cycle or an edge upwards (seed %i)', (seed) => {
        const roll = dice(seed + 1000);
        let grown = generated(seed);
        if (grown.nodes.length === 0) return;
        for (let step = 0; step < 60; step += 1) {
            const pick = () => grown.nodes[roll(grown.nodes.length)]!;
            const [from, to] = [pick(), pick()];
            const allowed = canRead(grown, to.name, from.name);
            const next = connect(grown, from.name, to.name);
            expect(node(next, to.name).inputs.includes(from.name)).toBe(allowed);
            grown = frozen(next);
        }
        expect(hasCycle(grown)).toBe(false);
        for (const reader of grown.nodes) {
            expect(new Set(reader.inputs).size).toBe(reader.inputs.length);
            for (const input of reader.inputs) {
                const layer = LAYERS.indexOf(input.split('_')[0] as Layer);
                expect(layer).toBeLessThanOrEqual(LAYERS.indexOf(layerOf(reader)));
            }
        }
    });
});

describe('single nodes', () => {
    it('changes only the node named', () => {
        const next = updateNode(demo(), 'silver_a', { doc: 'Neu.', sql: 'SELECT 2 FROM {bronze_a}' });
        expect(node(next, 'silver_a')).toEqual({
            ...node(demo(), 'silver_a'),
            doc: 'Neu.',
            sql: 'SELECT 2 FROM {bronze_a}',
        });
        expect(node(next, 'bronze_a')).toEqual(node(demo(), 'bronze_a'));
        expect(node(next, 'gold_a')).toEqual(node(demo(), 'gold_a'));
        expect(names(next.nodes)).toEqual(names(demo().nodes));
    });

    it('tells inputs of other pipelines from the nodes of this one', () => {
        const spec = pipeline(source('bronze_a'), sql('gold_a', ['silver_fremd', 'bronze_a', 'gold_fremd']));
        expect(externalInputs(spec, node(spec, 'gold_a'))).toEqual(['silver_fremd', 'gold_fremd']);
        expect(externalInputs(spec, node(spec, 'bronze_a'))).toEqual([]);
    });
});

type Placed = ReturnType<typeof layout>['nodes'][number];
const middle = (box: Placed) => ({ x: box.x + box.width / 2, y: box.y + box.height / 2 });
const apart = (a: Placed, b: Placed) =>
    a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;

describe('the canvas', () => {
    it('has a size without any node', () => {
        const empty = layout(frozen(emptyPipeline()));
        expect(empty.nodes).toEqual([]);
        expect(empty.edges).toEqual([]);
        expect(empty.width).toBeGreaterThan(0);
        expect(empty.height).toBeGreaterThan(0);
    });

    it('draws the edges of the file and none to another pipeline', () => {
        const spec = pipeline(source('bronze_a'), sql('silver_a', ['bronze_a', 'silver_fremd']));
        const { edges } = layout(spec);
        expect(edges.map(({ from, to }) => [from, to])).toEqual([['bronze_a', 'silver_a']]);
        expect(edges[0]!.path).toMatch(/^M/);
    });

    it.each(SEEDS)('places every node once, inside, without overlap (seed %i)', (seed) => {
        const spec = generated(seed);
        const drawn = layout(spec);
        expect(names(drawn.nodes).sort()).toEqual(names(spec.nodes).sort());
        for (const box of drawn.nodes) {
            expect(box.layer).toBe(layerOf(node(spec, box.name)));
            expect(box.width).toBeGreaterThan(0);
            expect(box.height).toBeGreaterThan(0);
            expect(Math.min(box.x, box.y)).toBeGreaterThanOrEqual(0);
            expect(box.x + box.width).toBeLessThanOrEqual(drawn.width);
            expect(box.y + box.height).toBeLessThanOrEqual(drawn.height);
            for (const other of drawn.nodes) {
                if (other !== box) expect(apart(box, other), `${box.name} and ${other.name}`).toBe(true);
                if (LAYERS.indexOf(box.layer) < LAYERS.indexOf(other.layer)) {
                    expect(box.x + box.width).toBeLessThan(other.x);
                }
            }
        }
        for (const layer of LAYERS) {
            const boxes = drawn.nodes.filter((box) => box.layer === layer).sort((a, b) => a.y - b.y);
            expect(names(boxes)).toEqual(names(column(spec, layer)));
        }
        const wanted = spec.nodes.flatMap((reader) =>
            reader.inputs.filter((input) => node(spec, input)).map((input) => `${input}>${reader.name}`),
        );
        expect(drawn.edges.map(({ from, to }) => `${from}>${to}`).sort()).toEqual(wanted.sort());
        for (const edge of drawn.edges) expect(edge.path).not.toMatch(/NaN|undefined|Infinity/);
    });

    it('finds the node under the pointer', () => {
        const drawn = layout(demo());
        for (const box of drawn.nodes) {
            expect(nodeAt(drawn, middle(box).x, middle(box).y)).toBe(box.name);
            expect(nodeAt(drawn, box.x + 1, box.y + 1)).toBe(box.name);
        }
        expect(nodeAt(drawn, -10, -10)).toBeNull();
        expect(nodeAt(drawn, drawn.width + 10, drawn.height + 10)).toBeNull();
        const bronze = drawn.nodes.find((box) => box.layer === 'bronze')!;
        const beforeSilver = drawn.nodes.find((box) => box.layer === 'silver')!.x - 1;
        expect(beforeSilver).toBeGreaterThan(bronze.x + bronze.width);
        expect(nodeAt(drawn, beforeSilver, middle(bronze).y)).toBeNull();
    });

    it.each(SEEDS)('drops a node where its centre is let go (seed %i)', (seed) => {
        const spec = generated(seed);
        const drawn = layout(spec);
        for (const layer of LAYERS) {
            const boxes = drawn.nodes.filter((box) => box.layer === layer).sort((a, b) => a.y - b.y);
            boxes.forEach((box, own) => {
                expect(indexAt(drawn, box.name, -1000)).toBe(0);
                expect(indexAt(drawn, box.name, drawn.height + 1000)).toBe(boxes.length - 1);
                boxes.forEach((other, index) => {
                    // Just past the centre of the other node, seen from the node's own place.
                    const y = middle(other).y + Math.sign(index - own);
                    expect(indexAt(drawn, box.name, y), `${box.name} to ${other.name}`).toBe(index);
                });
            });
        }
    });
});
