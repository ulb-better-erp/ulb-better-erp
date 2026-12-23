import { draw, HEIGHT, MARGIN, WIDTH, type Answer, type ChartSpec, type Mark } from '../bi/chart';
import { t } from '../i18n';

/**
 * A dashboard tile's chart (#414, BI-07, okf/design/components/chart.md): the shapes of `bi/chart.ts`
 * as SVG, with a data table below for assistive technology and keyboard users. Series differ by colour
 * and by dash or opacity, never by colour alone (WCAG 1.4.1). Only colour classes the client already
 * uses (CSS budget DS-PERF-01).
 */
const STYLES = [
    { colour: 'text-sky-800 dark:text-sky-300', dash: undefined, opacity: 1 },
    { colour: 'text-zinc-600 dark:text-zinc-400', dash: '6 4', opacity: 0.8 },
    { colour: 'text-zinc-900 dark:text-zinc-100', dash: '2 3', opacity: 0.6 },
    { colour: 'text-sky-900 dark:text-sky-100', dash: '8 3 2 3', opacity: 0.4 },
] as const;

function MarkShape({ mark }: { mark: Mark }) {
    const style = STYLES[mark.series] ?? STYLES[0];
    switch (mark.shape) {
        case 'path':
            return (
                <path
                    d={mark.d}
                    className={style.colour}
                    fill={mark.filled ? 'currentColor' : 'none'}
                    fillOpacity={mark.filled ? 0.25 : undefined}
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeDasharray={style.dash}
                />
            );
        case 'rect':
            return (
                <rect
                    x={mark.x}
                    y={mark.y}
                    width={mark.width}
                    height={mark.height}
                    className={style.colour}
                    fill="currentColor"
                    fillOpacity={mark.shade ?? style.opacity}
                >
                    <title>{mark.label}</title>
                </rect>
            );
        case 'circle':
            return (
                <circle
                    cx={mark.cx}
                    cy={mark.cy}
                    r="4"
                    className={style.colour}
                    fill="currentColor"
                    fillOpacity={style.opacity}
                >
                    <title>{mark.label}</title>
                </circle>
            );
        case 'arc':
            return (
                <path d={mark.d} className={style.colour} fill="currentColor" fillOpacity={style.opacity}>
                    <title>{mark.label}</title>
                </path>
            );
    }
}

function DataTable({ answer }: { answer: Answer }) {
    const table = draw({ kind: 'table' }, answer);
    if (table.type !== 'table') return null;
    return (
        <table className="w-full text-left text-sm">
            <thead>
                <tr>
                    {table.columns.map((column) => (
                        <th key={column} scope="col" className="font-semibold">
                            {column}
                        </th>
                    ))}
                </tr>
            </thead>
            <tbody>
                {table.rows.map((row, index) => (
                    <tr key={index}>
                        {row.map((cell, at) => (
                            <td key={at}>{cell}</td>
                        ))}
                    </tr>
                ))}
            </tbody>
        </table>
    );
}

export default function Chart({ title, chart, answer }: { title: string; chart: ChartSpec; answer: Answer }) {
    const drawing = draw(chart, answer);
    if (drawing.type === 'table') return <DataTable answer={answer} />;
    if (drawing.type === 'empty')
        return <p className="text-sm text-zinc-600 dark:text-zinc-400">{t('bi.chart.empty')}</p>;
    if (drawing.type === 'kpi') {
        return (
            <p>
                <span className="text-2xl font-semibold">{drawing.value}</span>{' '}
                <span className="text-sm text-zinc-600 dark:text-zinc-400">{drawing.label}</span>
            </p>
        );
    }
    return (
        <figure>
            <svg
                role="img"
                aria-label={t('bi.chart.label', { title })}
                viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
                className="w-full"
            >
                <g className="text-zinc-600 dark:text-zinc-400" fill="currentColor" fontSize="12">
                    {drawing.yTicks.map((tick) => (
                        <text key={`y${tick.at}`} x={MARGIN.left - 6} y={tick.at + 4} textAnchor="end">
                            {tick.label}
                        </text>
                    ))}
                    {drawing.xTicks.map((tick) => (
                        <text key={`x${tick.at}`} x={tick.at} y={HEIGHT - MARGIN.bottom + 18} textAnchor="middle">
                            {tick.label}
                        </text>
                    ))}
                </g>
                {drawing.marks.map((mark, index) => (
                    <MarkShape key={index} mark={mark} />
                ))}
            </svg>
            {drawing.legend.length > 0 && (
                <ul aria-label={t('bi.chart.legend')} className="flex flex-wrap gap-4 text-sm">
                    {drawing.legend.map((name, index) => (
                        <li key={name} className={(STYLES[index] ?? STYLES[STYLES.length - 1]!).colour}>
                            {name}
                        </li>
                    ))}
                </ul>
            )}
            <details className="mt-2 text-sm">
                <summary>{t('bi.chart.data')}</summary>
                <DataTable answer={answer} />
            </details>
        </figure>
    );
}
