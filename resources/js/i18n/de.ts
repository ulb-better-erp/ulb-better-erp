// German UI texts (UX-06). Every visible text goes through t(); only German ships.
// One file per top-level key in ./de/ (`./de/tickets.ts` holds `tickets`), so a
// bundle adds its own file and never edits this one (okf/architecture/shell.md).
import type { Texts } from './texts';

const files = import.meta.glob<{ default: object }>('./de/*.ts', { eager: true });

export const de = Object.fromEntries(
    Object.entries(files).map(([path, module]) => [path.slice('./de/'.length, -'.ts'.length), module.default]),
) as unknown as Texts;
