/** A card on the board (`CardView` of the server). */
export interface BoardCard {
    id: number;
    title: string;
    state: string;
    sync_state: string;
    blocked: boolean;
    /** Ticked and all entries of the work item's checklist. */
    checklist: [number, number];
}

/** A part of a column: `doing` ("in Arbeit") or `done` ("fertig"). */
export interface BoardPart {
    key: 'doing' | 'done';
    label: string;
    cards: BoardCard[];
}

/** A column with its header (`ColumnView` of the server). */
export interface BoardColumn {
    id: number;
    name: string;
    wip_limit: number | null;
    split: boolean;
    done: boolean;
    count: number;
    /** `2 von 3`, or the count alone. */
    wip: string;
    over: boolean;
    parts: BoardPart[];
}

/** The board of a space (`BoardView` of the server). */
export interface Board {
    space: { id: number; name: string };
    version: number;
    columns: BoardColumn[];
    may_move: boolean;
    may_manage: boolean;
}
