// The lifecycle of a service on its page (SLC-01): the engineering phase and the eight operating practices with their
// FitSM process, what the phase offers of each, and the open count of a practice that is built. Pure helpers; the
// component is Lifecycle.tsx.

import { t } from '../i18n';
import { germanDate } from './feedback';

export type Access = 'not_offered' | 'write' | 'read_only';

export interface Practice {
    key: string;
    label: string;
    fitsm: string;
    access: Access;
    /** None while the practice is not built yet or switched off. */
    count: { open: number; next_date: string | null } | null;
}

export interface Lifecycle {
    phase: number;
    phase_label: string;
    segment_label: string;
    status: string;
    /** The end of the service: announced or reached; none while not in sight. */
    retirement: 'announced' | 'retired' | null;
    practices: Practice[];
}

export function lifecyclePath(serviceId: number): string {
    return `/api/services/${serviceId}/practices`;
}

/** The phase line: number, name and phase group (SLC-01.1). */
export function phaseLine(loaded: Lifecycle): string {
    return t('services.lifecycle.phase', {
        number: String(loaded.phase),
        phase: loaded.phase_label,
        segment: loaded.segment_label,
        status: loaded.status,
    });
}

/** What the phase offers of a practice, in words, never by colour alone. */
export function accessText(practice: Practice): string {
    return t(`services.lifecycle.access.${practice.access}`);
}

/**
 * What a practice has to say for this service. Retirement names the status of an announced or reached end and that
 * nothing is due otherwise (SLC-01.9); every other practice its open count, or that it is not available yet.
 */
export function stateText(practice: Practice, loaded: Pick<Lifecycle, 'retirement' | 'status'>): string {
    if (practice.key === 'retirement') {
        return loaded.retirement === null ? t('services.lifecycle.nothing_due') : loaded.status;
    }
    if (practice.count === null) return t('services.lifecycle.not_built');
    return t('services.lifecycle.open', { count: String(practice.count.open) });
}

/** One service of the lifecycle overview (SLC-01.4). */
export interface OverviewRow {
    id: number;
    service_id: string;
    name: string;
    phase_number: number;
    phase_label: string;
    status: string;
    counts: Record<'changes' | 'problems' | 'reviews', Practice['count']>;
}

/**
 * A count of the overview: open changes and problems as a number, the next review as its date; a practice that is not
 * built yet says so instead of 0.
 */
export function overviewCount(row: OverviewRow, key: 'changes' | 'problems' | 'reviews'): string {
    const count = row.counts[key];
    if (count === null) return t('services.lifecycle.not_built');
    if (key === 'reviews')
        return count.next_date === null ? t('services.lifecycle.no_review') : germanDate(count.next_date);
    return String(count.open);
}
