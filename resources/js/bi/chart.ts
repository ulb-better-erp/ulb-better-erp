/**
 * Drawing of a dashboard tile (#414, BI-07): the chart block of a spec (`ulb-dashboard/1`) and the
 * rows of its query become plain shapes. No expression, no script and no style comes from the spec
 * or the rows: names pick columns, values become numbers or text (okf/architecture/bi-platform.md).
 * [V] Drawn as SVG by `Chart.tsx` instead of Vega-Lite: no new dependency, nothing to evaluate, and
 * the image and CSS budgets hold.
 */

export const KINDS = ['kpi', 'line', 'area', 'bar', 'stacked_bar', 'scatter', 'pie', 'table', 'heatmap'] as const;
export type Kind = (typeof KINDS)[number];

export interface ChartSpec {
    kind: Kind;
    x?: string | null;
    y?: string | null;
    color?: string | null;
}

export interface Answer {
    columns: string[];
    rows: Record<string, unknown>[];
    truncated: boolean;
}

export interface Tick {
    at: number;
    label: string;
}

export type Mark =
    | { shape: 'path'; d: string; series: number; filled: boolean }
    | {
          shape: 'rect';
          x: number;
          y: number;
          width: number;
          height: number;
          series: number;
          label: string;
          shade?: number;
      }
    | { shape: 'circle'; cx: number; cy: number; series: number; label: string }
    | { shape: 'arc'; d: string; series: number; label: string };

export type Drawing =
    | { type: 'kpi'; value: string; label: string }
    | { type: 'table'; columns: string[]; rows: string[][] }
    | { type: 'empty' }
    | { type: 'plot'; xTicks: Tick[]; yTicks: Tick[]; marks: Mark[]; legend: string[] };

/** Size of the drawing area, in SVG units; the SVG scales to its box. */
export const WIDTH = 640;
export const HEIGHT = 320;
export const MARGIN = { left: 56, right: 16, top: 16, bottom: 40 } as const;
/** Series beyond this share the last style. */
export const SERIES_STYLES = 4;
const PLOT = { x0: MARGIN.left, x1: WIDTH - MARGIN.right, y0: HEIGHT - MARGIN.bottom, y1: MARGIN.top };
const MAX_X_LABELS = 8;

const numberFormat = new Intl.NumberFormat('de-DE', { maximumFractionDigits: 2 });

/** A cell as text: numbers in German notation, nothing as an en dash. */
export function cellText(value: unknown): string {
    if (value === null || value === undefined) return '–';
    if (typeof value === 'number') return numberFormat.format(value);
    if (typeof value === 'string' || typeof value === 'boolean') return String(value);
    return JSON.stringify(value);
}

/** A cell as number; text that is a number counts (Postgres `numeric` arrives as text). */
export function cellNumber(value: unknown): number | null {
    if (typeof value === 'number' && Number.isFinite(value)) return value;
    if (typeof value === 'string' && value.trim() !== '' && Number.isFinite(Number(value))) return Number(value);
    return null;
}

function round(value: number): number {
    return Math.round(value * 100) / 100;
}

/** Up to about five round ticks covering `[low, high]`, zero included. */
export function niceTicks(low: number, high: number): number[] {
    const min = Math.min(0, low);
    const max = Math.max(0, high);
    if (min === max) return [0, 1];
    const raw = (max - min) / 5;
    const power = 10 ** Math.floor(Math.log10(raw));
    const step = [1, 2, 5, 10].map((factor) => factor * power).find((candidate) => candidate >= raw) ?? raw;
    const ticks: number[] = [];
    for (let at = Math.floor(min / step) * step; at < max + step; at += step) {
        ticks.push(Number(at.toPrecision(12)));
        if (at >= max) break;
    }
    return ticks;
}

interface Linear {
    at(value: number): number;
    ticks: number[];
}

function linear(values: number[], from: number, to: number): Linear {
    const ticks = niceTicks(Math.min(...values, 0), Math.max(...values, 0));
    const low = ticks[0]!;
    const high = ticks[ticks.length - 1]!;
    return { at: (value) => round(from + ((value - low) / (high - low)) * (to - from)), ticks };
}

function distinct(rows: Record<string, unknown>[], column: string): string[] {
    return [...new Set(rows.map((row) => cellText(row[column])))];
}

function xTicksOf(categories: string[], at: (index: number) => number): Tick[] {
    const every = Math.max(1, Math.ceil(categories.length / MAX_X_LABELS));
    return categories.flatMap((label, index) => (index % every === 0 ? [{ at: at(index), label }] : []));
}

function yTicksOf(scale: Linear): Tick[] {
    return scale.ticks.map((value) => ({ at: scale.at(value), label: numberFormat.format(value) }));
}

/** Rows grouped by the colour column (one group without one), in first-seen order. */
function groups(
    rows: Record<string, unknown>[],
    color: string | null | undefined,
): [string, Record<string, unknown>[]][] {
    if (!color) return [['', rows]];
    const map = new Map<string, Record<string, unknown>[]>();
    for (const row of rows) {
        const key = cellText(row[color]);
        map.set(key, [...(map.get(key) ?? []), row]);
    }
    return [...map.entries()];
}

function lineDrawing(spec: ChartSpec, answer: Answer, filled: boolean): Drawing {
    const x = spec.x!;
    const y = spec.y!;
    const categories = distinct(answer.rows, x).sort();
    const step = categories.length > 1 ? (PLOT.x1 - PLOT.x0) / (categories.length - 1) : 0;
    const xAt = (index: number) => round(categories.length > 1 ? PLOT.x0 + index * step : (PLOT.x0 + PLOT.x1) / 2);
    const scale = linear(
        answer.rows.map((row) => cellNumber(row[y]) ?? 0),
        PLOT.y0,
        PLOT.y1,
    );
    const series = groups(answer.rows, spec.color);
    const marks: Mark[] = series.map(([, rows], index) => {
        const points = rows
            .map((row) => [categories.indexOf(cellText(row[x])), cellNumber(row[y]) ?? 0] as const)
            .sort((a, b) => a[0] - b[0])
            .map(([at, value]) => `${xAt(at)},${scale.at(value)}`);
        const line = `M${points.join('L')}`;
        const d =
            filled && points.length > 0
                ? `${line}L${points.at(-1)!.split(',')[0]},${scale.at(0)}L${points[0]!.split(',')[0]},${scale.at(0)}Z`
                : line;
        return { shape: 'path', d, series: Math.min(index, SERIES_STYLES - 1), filled };
    });
    return {
        type: 'plot',
        xTicks: xTicksOf(categories, xAt),
        yTicks: yTicksOf(scale),
        marks,
        legend: legendOf(spec, series),
    };
}

function legendOf(spec: ChartSpec, series: [string, unknown][]): string[] {
    return spec.color ? series.map(([name]) => name) : [];
}

function barDrawing(spec: ChartSpec, answer: Answer, stacked: boolean): Drawing {
    const x = spec.x!;
    const y = spec.y!;
    const categories = distinct(answer.rows, x);
    const series = groups(answer.rows, spec.color);
    const totals = categories.map((category) =>
        answer.rows
            .filter((row) => cellText(row[x]) === category)
            .reduce((sum, row) => sum + (cellNumber(row[y]) ?? 0), 0),
    );
    const scale = linear(stacked ? totals : answer.rows.map((row) => cellNumber(row[y]) ?? 0), PLOT.y0, PLOT.y1);
    const band = (PLOT.x1 - PLOT.x0) / Math.max(1, categories.length);
    const inner = band * 0.8;
    const width = stacked ? inner : inner / series.length;
    const base = categories.map(() => 0);
    const marks: Mark[] = [];
    series.forEach(([name, rows], index) => {
        for (const row of rows) {
            const at = categories.indexOf(cellText(row[x]));
            const value = cellNumber(row[y]) ?? 0;
            const from = stacked ? base[at]! : 0;
            const to = from + value;
            if (stacked) base[at] = to;
            const left = PLOT.x0 + at * band + band * 0.1 + (stacked ? 0 : index * width);
            const top = scale.at(Math.max(from, to));
            marks.push({
                shape: 'rect',
                x: round(left),
                y: top,
                width: round(width),
                height: round(Math.abs(scale.at(from) - scale.at(to))),
                series: Math.min(index, SERIES_STYLES - 1),
                label: `${cellText(row[x])}${name ? `, ${name}` : ''}: ${cellText(row[y])}`,
            });
        }
    });
    const xAt = (index: number) => round(PLOT.x0 + index * band + band / 2);
    return {
        type: 'plot',
        xTicks: xTicksOf(categories, xAt),
        yTicks: yTicksOf(scale),
        marks,
        legend: legendOf(spec, series),
    };
}

function scatterDrawing(spec: ChartSpec, answer: Answer): Drawing {
    const x = spec.x!;
    const y = spec.y!;
    const xScale = linear(
        answer.rows.map((row) => cellNumber(row[x]) ?? 0),
        PLOT.x0,
        PLOT.x1,
    );
    const yScale = linear(
        answer.rows.map((row) => cellNumber(row[y]) ?? 0),
        PLOT.y0,
        PLOT.y1,
    );
    const series = groups(answer.rows, spec.color);
    const marks: Mark[] = series.flatMap(([name, rows], index) =>
        rows.map((row) => ({
            shape: 'circle' as const,
            cx: xScale.at(cellNumber(row[x]) ?? 0),
            cy: yScale.at(cellNumber(row[y]) ?? 0),
            series: Math.min(index, SERIES_STYLES - 1),
            label: `${name ? `${name}: ` : ''}${cellText(row[x])}, ${cellText(row[y])}`,
        })),
    );
    const xTicks = xScale.ticks.map((value) => ({ at: xScale.at(value), label: numberFormat.format(value) }));
    return { type: 'plot', xTicks, yTicks: yTicksOf(yScale), marks, legend: legendOf(spec, series) };
}

function pieDrawing(spec: ChartSpec, answer: Answer): Drawing {
    const y = spec.y!;
    const color = spec.color!;
    const slices = answer.rows.map((row) => ({
        name: cellText(row[color]),
        value: Math.max(0, cellNumber(row[y]) ?? 0),
    }));
    const total = slices.reduce((sum, slice) => sum + slice.value, 0);
    const [cx, cy, r] = [WIDTH / 2, HEIGHT / 2, HEIGHT / 2 - MARGIN.top];
    let angle = -Math.PI / 2;
    const point = (at: number) => `${round(cx + r * Math.cos(at))},${round(cy + r * Math.sin(at))}`;
    const marks: Mark[] = slices.map((slice, index) => {
        const sweep = total === 0 ? 0 : (slice.value / total) * Math.PI * 2;
        const start = angle;
        angle += sweep;
        const d =
            sweep >= Math.PI * 2 - 1e-9
                ? `M${cx - r},${cy}A${r},${r} 0 1 1 ${cx + r},${cy}A${r},${r} 0 1 1 ${cx - r},${cy}Z`
                : `M${cx},${cy}L${point(start)}A${r},${r} 0 ${sweep > Math.PI ? 1 : 0} 1 ${point(angle)}Z`;
        return {
            shape: 'arc',
            d,
            series: Math.min(index, SERIES_STYLES - 1),
            label: `${slice.name}: ${cellText(slice.value)}`,
        };
    });
    return { type: 'plot', xTicks: [], yTicks: [], marks, legend: slices.map((slice) => slice.name) };
}

function heatmapDrawing(spec: ChartSpec, answer: Answer): Drawing {
    const x = spec.x!;
    const y = spec.y!;
    const value = spec.color!;
    const columns = distinct(answer.rows, x);
    const lines = distinct(answer.rows, y);
    const values = answer.rows.map((row) => cellNumber(row[value]) ?? 0);
    const high = Math.max(...values, 0);
    const width = (PLOT.x1 - PLOT.x0) / Math.max(1, columns.length);
    const height = (PLOT.y0 - PLOT.y1) / Math.max(1, lines.length);
    const marks: Mark[] = answer.rows.map((row) => {
        const amount = cellNumber(row[value]) ?? 0;
        return {
            shape: 'rect',
            x: round(PLOT.x0 + columns.indexOf(cellText(row[x])) * width),
            y: round(PLOT.y1 + lines.indexOf(cellText(row[y])) * height),
            width: round(width),
            height: round(height),
            series: 0,
            shade: high === 0 ? 0 : round(0.15 + (0.85 * amount) / high),
            label: `${cellText(row[x])}, ${cellText(row[y])}: ${cellText(row[value])}`,
        };
    });
    const xTicks = xTicksOf(columns, (index) => round(PLOT.x0 + index * width + width / 2));
    const yTicks = lines.map((label, index) => ({ at: round(PLOT.y1 + index * height + height / 2), label }));
    return { type: 'plot', xTicks, yTicks, marks, legend: [] };
}

/** The drawing of `spec` over `answer`; a tile without rows is `empty`. */
export function draw(spec: ChartSpec, answer: Answer): Drawing {
    if (spec.kind === 'table') {
        return {
            type: 'table',
            columns: answer.columns,
            rows: answer.rows.map((row) => answer.columns.map((column) => cellText(row[column]))),
        };
    }
    if (answer.rows.length === 0) return { type: 'empty' };
    switch (spec.kind) {
        case 'kpi':
            return { type: 'kpi', value: cellText(answer.rows[0]![spec.y!]), label: spec.y! };
        case 'line':
        case 'area':
            return lineDrawing(spec, answer, spec.kind === 'area');
        case 'bar':
        case 'stacked_bar':
            return barDrawing(spec, answer, spec.kind === 'stacked_bar');
        case 'scatter':
            return scatterDrawing(spec, answer);
        case 'pie':
            return pieDrawing(spec, answer);
        case 'heatmap':
            return heatmapDrawing(spec, answer);
    }
}
