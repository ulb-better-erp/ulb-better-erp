// What the pages `/okr`, `/okr/check-ins`, `/okr/roadmap` and the command `strategy_okr.index` read
// (bundle strategy-okr, issues 98 and 99).
import { t } from '../i18n';

export interface KeyResult {
    id: number;
    title: string;
    unit: string;
    baseline: number;
    target: number;
    current: number | null;
    progress: number;
    last_on: string | null;
    change: number | null;
    stale: boolean;
    note: string;
    check_ins: number;
}

export interface ItemCounts {
    total: number;
    open: number;
    done: number;
}

export interface Measure {
    id: number;
    title: string;
    description: string;
    quarter: string | null;
    items: ItemCounts;
}

export interface Objective {
    id: number;
    reference: string;
    title: string;
    description: string;
    contributes_to: { id: number; reference: string; title: string } | null;
    key_results: KeyResult[];
    measures: Measure[];
    progress: number;
}

export interface Release {
    state: 'strategy' | 'pending' | 'released';
    released_on: string | null;
    may_release: boolean;
}

export interface UnitOkr {
    id: number;
    name: string;
    kind: string;
    depth: number;
    may_write: boolean;
    may_check_in: boolean;
    release: Release;
    objectives: Objective[];
}

export interface Quarter {
    key: string;
    label: string;
}

export interface Overview {
    period: string;
    label: string;
    quarters: Quarter[];
    units: UnitOkr[];
}

/** The release state in words (STR-06). */
export function releaseText(release: Release): string {
    if (release.state === 'strategy') return t('okr.release.strategy');
    if (release.state === 'released' && release.released_on !== null) {
        return t('okr.release.released', { date: release.released_on });
    }
    return t('okr.release.pending');
}

/** A number as German text: decimal comma, at most three places. */
export function numberText(value: number): string {
    return value.toLocaleString('de-DE', { maximumFractionDigits: 3 });
}

/** A key result in words, such as `0 → 80 %, erreicht 20 %`. */
export function keyResultText(result: KeyResult): string {
    const unit = result.unit === '' ? '' : ` ${result.unit}`;
    const span = `${numberText(result.baseline)} → ${numberText(result.target)}${unit}`;
    return result.current === null
        ? t('okr.keyResult.open', { span })
        : t('okr.keyResult.reached', { span, current: `${numberText(result.current)}${unit}` });
}

/** The periods offered as tabs: the year of `period`, its halves and the next year. */
export function periodChoices(period: string): { key: string; label: string }[] {
    const year = Number(period.slice(0, 4));
    return [
        { key: String(year), label: String(year) },
        { key: `${year}-H1`, label: t('okr.half', { half: '1', year: String(year) }) },
        { key: `${year}-H2`, label: t('okr.half', { half: '2', year: String(year) }) },
        { key: String(year + 1), label: String(year + 1) },
    ];
}

/** The objectives of the units above `unit` on the page, which an objective of `unit` may contribute to. */
export function contributionChoices(units: UnitOkr[], unit: UnitOkr): Objective[] {
    const index = units.findIndex((candidate) => candidate.id === unit.id);
    const above: Objective[] = [];
    let depth = unit.depth;
    for (let at = index - 1; at >= 0; at -= 1) {
        const candidate = units[at];
        if (candidate === undefined || candidate.depth >= depth) continue;
        above.push(...candidate.objectives);
        depth = candidate.depth;
    }
    return above;
}

/** The work items of a measure as numbers only (STR-09). */
export function itemsText(items: ItemCounts): string {
    if (items.total === 0) return t('okr.items.none');
    return t('okr.items.counts', { total: String(items.total), open: String(items.open), done: String(items.done) });
}

/** The latest check-in in words (STR-08): its day and the change since the one before. */
export function checkInText(result: KeyResult): string {
    if (result.last_on === null) return t('okr.report.never');
    const unit = result.unit === '' ? '' : ` ${result.unit}`;
    if (result.change === null) return t('okr.report.first', { date: result.last_on });
    const sign = result.change > 0 ? '+' : '';
    return t('okr.report.changed', { date: result.last_on, change: `${sign}${numberText(result.change)}${unit}` });
}

/** The measures of a unit for one roadmap column; `null` collects the unplanned ones. */
export function measuresIn(unit: UnitOkr, quarter: string | null): { objective: Objective; measure: Measure }[] {
    return unit.objectives.flatMap((objective) =>
        objective.measures.filter((measure) => measure.quarter === quarter).map((measure) => ({ objective, measure })),
    );
}

/** The work item IDs typed into a field, such as `WI-12, WI-13`. */
export function itemIds(text: string): string[] {
    return text
        .split(/[\s,;]+/)
        .map((id) => id.trim().toUpperCase())
        .filter((id) => id !== '');
}
