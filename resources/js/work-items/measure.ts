import { t } from '../i18n';

export interface MeasurePart {
    item: string;
    number: number;
    title: string;
    state: string;
    team: string;
    forecast_on: string | null;
    may_write: boolean;
}

export interface Measure {
    id: number;
    title: string;
    parts: MeasurePart[];
    hidden: number;
    forecast: { state: 'done' | 'on' | 'unknown'; date: string | null; slowest: string | null; missing: number };
}

/** The forecast line: it follows the slowest open part (WI-09). */
export function forecastText(forecast: Measure['forecast']): string {
    if (forecast.state === 'done') return t('workItems.measureDone');
    if (forecast.state === 'unknown') return t('workItems.measureUnknown', { missing: String(forecast.missing) });
    const date = forecast.date ?? '';
    return forecast.slowest === null
        ? t('workItems.measureOnHidden', { date })
        : t('workItems.measureOn', { date, ref: forecast.slowest });
}
