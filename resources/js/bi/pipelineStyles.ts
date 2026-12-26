/** Class lists the parts of the pipeline editor share; every class is used elsewhere already (DS-PERF-01). */
export const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
export const secondary = 'rounded-md border border-zinc-300 px-4 py-2 dark:border-zinc-600';

/** A button that is on or off (view, input, service). */
export function pressable(on: boolean): string {
    const base = 'inline-flex items-center rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-600';
    return on ? `${base} bg-zinc-200 dark:bg-zinc-700` : base;
}
