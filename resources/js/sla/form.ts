// The central catalog of request categories (issue 47, TKT-07, TKT-08): what the page shows and what its form sends.

export type Clock =
    | { kind: 'always' }
    | { kind: 'service_hours'; days: number[]; from: number; to: number; holidays: string[] };

export interface Sla {
    resolve_minutes: number;
    clock: Clock;
}

export interface Category {
    id: number;
    name: string;
    workflow_id: number | null;
    workflow: string | null;
    sla: Sla;
    sla_text: string;
}

/** The days a form offers; the API takes any set of weekdays (1 = Monday). */
export const DAY_SETS = {
    weekdays: [1, 2, 3, 4, 5],
    six: [1, 2, 3, 4, 5, 6],
    all: [1, 2, 3, 4, 5, 6, 7],
} as const;

export type DaySet = keyof typeof DAY_SETS;

/** What the form holds, as typed. */
export interface Form {
    name: string;
    workflow: string;
    hours: string;
    clock: 'always' | 'service_hours';
    days: DaySet;
    from: string;
    to: string;
    holidays: string;
}

export const EMPTY: Form = {
    name: '',
    workflow: '',
    hours: '8',
    clock: 'service_hours',
    days: 'weekdays',
    from: '8:00',
    to: '16:00',
    holidays: '',
};

export function apiPath(id?: number): string {
    return id === undefined ? '/api/sla-categories' : `/api/sla-categories/${id}`;
}

/** "8:00" or "08:30" as minutes after midnight; null for anything else. "24:00" is midnight at the end. */
export function parseTime(text: string): number | null {
    const match = /^(\d{1,2}):(\d{2})$/.exec(text.trim());
    if (match === null) return null;
    const minutes = Number(match[1]) * 60 + Number(match[2]);
    return Number(match[2]) < 60 && minutes <= 24 * 60 ? minutes : null;
}

export function formatTime(minutes: number): string {
    return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
}

/** Holidays typed as "24.12.2026" or "2026-12-24", one per line or comma; the ISO dates, or the first bad entry. */
export function parseHolidays(text: string): { dates: string[] } | { bad: string } {
    const dates: string[] = [];
    for (const raw of text.split(/[,\n]/)) {
        const entry = raw.trim();
        if (entry === '') continue;
        const german = /^(\d{1,2})\.(\d{1,2})\.(\d{4})$/.exec(entry);
        const iso = german
            ? `${german[3]}-${german[2]!.padStart(2, '0')}-${german[1]!.padStart(2, '0')}`
            : /^\d{4}-\d{2}-\d{2}$/.test(entry)
              ? entry
              : null;
        const parsed = iso === null ? NaN : Date.parse(`${iso}T00:00:00Z`);
        if (iso === null || Number.isNaN(parsed) || new Date(parsed).toISOString().slice(0, 10) !== iso) {
            return { bad: entry };
        }
        dates.push(iso);
    }
    return { dates };
}

export function formatHolidays(dates: string[]): string {
    return dates.map((iso) => iso.split('-').reverse().join('.')).join(', ');
}

function daySetOf(days: number[]): DaySet {
    const key = [...days].sort((a, b) => a - b).join(',');
    const found = (Object.keys(DAY_SETS) as DaySet[]).find((set) => DAY_SETS[set].join(',') === key);
    return found ?? 'weekdays';
}

/** The form of a stored category. */
export function formOf(category: Category): Form {
    const clock = category.sla.clock;
    return {
        name: category.name,
        workflow: category.workflow_id === null ? '' : String(category.workflow_id),
        hours: String(Math.round((category.sla.resolve_minutes / 60) * 100) / 100),
        clock: clock.kind,
        days: clock.kind === 'service_hours' ? daySetOf(clock.days) : 'weekdays',
        from: clock.kind === 'service_hours' ? formatTime(clock.from) : EMPTY.from,
        to: clock.kind === 'service_hours' ? formatTime(clock.to) : EMPTY.to,
        holidays: clock.kind === 'service_hours' ? formatHolidays(clock.holidays) : '',
    };
}

/** What the form sends, or the reason it cannot (the server checks everything again). */
export function payloadOf(
    form: Form,
): { body: Record<string, unknown> } | { problem: 'hours' | 'time' | 'holiday'; detail?: string } {
    const hours = Number(form.hours.trim().replace(',', '.'));
    if (form.hours.trim() === '' || !Number.isFinite(hours) || hours <= 0) return { problem: 'hours' };
    const minutes = Math.round(hours * 60);
    let clock: Clock = { kind: 'always' };
    if (form.clock === 'service_hours') {
        const from = parseTime(form.from);
        const to = parseTime(form.to);
        if (from === null || to === null) return { problem: 'time' };
        const holidays = parseHolidays(form.holidays);
        if ('bad' in holidays) return { problem: 'holiday', detail: holidays.bad };
        clock = { kind: 'service_hours', days: [...DAY_SETS[form.days]], from, to, holidays: holidays.dates };
    }
    return {
        body: {
            name: form.name,
            workflow_id: form.workflow === '' ? null : Number(form.workflow),
            sla: { resolve_minutes: minutes, clock },
        },
    };
}
