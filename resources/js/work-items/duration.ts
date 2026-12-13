/** A duration in milliseconds as a short German text: "45 Min.", "3 Std. 5 Min.", "2 T. 4 Std.". */
export function duration(ms: number): string {
    const minutes = Math.max(0, Math.floor(ms / 60_000));
    const days = Math.floor(minutes / 1440);
    const hours = Math.floor((minutes % 1440) / 60);
    const rest = minutes % 60;
    if (days > 0) return hours > 0 ? `${days} T. ${hours} Std.` : `${days} T.`;
    if (hours > 0) return rest > 0 ? `${hours} Std. ${rest} Min.` : `${hours} Std.`;
    return `${rest} Min.`;
}
