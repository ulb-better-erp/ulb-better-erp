import { t } from '../i18n';

/** How often deployments happen, as the server words it (ulb_bundle_metrics_reports::dora::Cadence). */
export type Cadence =
    | { unit: 'per_day'; count: number }
    | { unit: 'per_week'; count: number }
    | { unit: 'per_month'; count: number }
    | { unit: 'rarely' };

/** A duration as the server words it (ulb_bundle_metrics_reports::dora::Span). */
export type Span =
    | { unit: 'minutes'; value: number }
    | { unit: 'hours_tenths'; value: number }
    | { unit: 'days_tenths'; value: number };

export interface Median {
    millis: number;
    span: Span;
    count: number;
}

export interface Dora {
    window_days: number;
    frequency: { deployments: number; cadence: Cadence; weekly: number[] };
    lead_time: Median | null;
    change_failure: { percent: number; incidents: number; deployments: number } | null;
    time_to_restore: Median | null;
}

export interface ServiceView {
    namespace: string;
    name: string;
    title: string;
    team: string | null;
}

export interface HealthView {
    availability_permille: number | null;
    response_ms: number | null;
    read_at: number | null;
    problem: string | null;
}

export interface Metrics {
    service: ServiceView;
    dora: Dora;
    health: HealthView | null;
    dashboard: string | null;
    projects: { path: string; read_at: number | null; problem: string | null }[];
    unread: string[];
}

/** The page of one service. */
export function servicePath(service: ServiceView): string {
    return `/service-metrics?service=${encodeURIComponent(`${service.namespace}/${service.name}`)}`;
}

/** Tenths with a German decimal comma, the comma left out for a whole number. */
export function tenths(value: number): string {
    const whole = Math.floor(value / 10);
    const rest = value % 10;
    return rest === 0 ? String(whole) : `${whole},${rest}`;
}

/** A cadence in words: "etwa 2-mal pro Woche". */
export function cadenceText(cadence: Cadence): string {
    switch (cadence.unit) {
        case 'per_day':
            return cadence.count === 1
                ? t('metrics.cadence.daily')
                : t('metrics.cadence.perDay', { count: String(cadence.count) });
        case 'per_week':
            return cadence.count === 1
                ? t('metrics.cadence.weekly')
                : t('metrics.cadence.perWeek', { count: String(cadence.count) });
        case 'per_month':
            return cadence.count === 1
                ? t('metrics.cadence.monthly')
                : t('metrics.cadence.perMonth', { count: String(cadence.count) });
        case 'rarely':
            return t('metrics.cadence.rarely');
    }
}

/** A duration in words: "3,5 Tage", "2,5 Std.", "40 Min.". */
export function spanText(span: Span): string {
    switch (span.unit) {
        case 'minutes':
            return t('metrics.span.minutes', { value: String(span.value) });
        case 'hours_tenths':
            return t('metrics.span.hours', { value: tenths(span.value) });
        case 'days_tenths':
            return t('metrics.span.days', { value: tenths(span.value) });
    }
}

/** An availability in tenths of a percent in words: "99,6 %". */
export function availabilityText(permille: number): string {
    return t('metrics.availability.value', { value: tenths(permille) });
}

/** A response time in milliseconds in words: "1,2 s" from a second on, else "350 ms". */
export function responseText(ms: number): string {
    return ms >= 1000 ? `${tenths(Math.round(ms / 100))} s` : `${ms} ms`;
}

/** A period of a unit's reports (issue 108, KPI-04). */
export interface ReportPeriod {
    period: string;
    label: string;
    state: 'released' | 'pending';
    report_id: number | null;
    released_on: string | null;
    may_release: boolean;
}

/** A unit whose reports the viewer reads, at the viewer's level. */
export interface UnitReports {
    id: number;
    name: string;
    level: 'head' | 'above' | 'top';
    periods: ReportPeriod[];
}

/** A service as frozen in a released report. */
export interface ReportService {
    namespace: string;
    name: string;
    title: string;
    team: string | null;
    dora: Dora;
    health: HealthView | null;
}

export interface Report {
    id: number;
    unit: string;
    period: string;
    label: string;
    released_on: string;
    services: ReportService[];
}

/** The state of a report period in words (KPI-04, KPI-05). */
export function reportStateText(period: ReportPeriod): string {
    return period.state === 'released' && period.released_on !== null
        ? t('metrics.reports.released', { date: period.released_on })
        : t('metrics.reports.pending');
}
