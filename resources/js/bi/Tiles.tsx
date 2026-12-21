import type { Tile, TileAnswer } from './builder';
import { t, type TextKey } from '../i18n';
import Chart from '../ui/Chart';

/** Why a tile has no answer, by the status of its query. */
export function statusText(status: number | undefined): string {
    const known = ['404', '422', '503', '504'];
    const key = known.includes(String(status)) ? String(status) : 'other';
    return t(`bi.tileStatus.${key}` as TextKey);
}

/**
 * The tiles of a dashboard (#414): one column on a phone, side by side where there is room; a tile
 * without an answer says why, the others still draw.
 */
export default function Tiles({ tiles, answers }: { tiles: Tile[]; answers: TileAnswer[] }) {
    return (
        <div className="flex flex-wrap gap-4">
            {tiles.map((tile) => {
                const answer = answers.find((candidate) => candidate.id === tile.id);
                return (
                    <section key={tile.id} aria-label={tile.title} className="w-full max-w-2xl min-w-0">
                        <h2 className="mb-2 text-lg font-semibold">{tile.title}</h2>
                        {answer?.answer ? (
                            <Chart title={tile.title} chart={tile.chart} answer={answer.answer} />
                        ) : (
                            <p className="text-sm text-zinc-600 dark:text-zinc-400">{statusText(answer?.status)}</p>
                        )}
                    </section>
                );
            })}
        </div>
    );
}
