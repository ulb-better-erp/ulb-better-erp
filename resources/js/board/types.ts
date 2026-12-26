/** A card on the board (`CardView` of the server). */
export interface BoardCard {
    id: number;
    title: string;
    state: string;
    sync_state: string;
    blocked: boolean;
    /** Ticked and all entries of the work item's checklist. */
    checklist: [number, number];
    /** In how many columns the card stands (a field with several values). */
    copies: number;
}

/** The key of a part: `doing` ("in Arbeit") or `done` ("fertig"). */
export type PartKey = 'doing' | 'done';

/** A part of a field or merged cell with its cards. */
export interface BoardPart {
    key: PartKey;
    label: string;
    cards: BoardCard[];
}

/** A column with its header (`ColumnView` of the server); the cards are in the lanes. */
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
    parts: { key: PartKey; label: string }[];
    /** Derived from field values (#219). */
    derived: boolean;
    /** In the axis subset; `false`: a value outside it, no drop target. */
    selected: boolean;
}

/** The field of a lane in one column; `cell` names the merged cell that covers it. */
export interface BoardField {
    column_id: number;
    cell: number | null;
    parts: BoardPart[];
}

/** A lane (row) with one field per column. */
export interface BoardLane {
    id: number;
    name: string;
    /** A priority queue (#28): the cards of each place stand in rank order. */
    queue: boolean;
    count: number;
    fields: BoardField[];
}

/** A merged cell (#27): lanes and columns from first to last, by index, with its own WIP limit. */
export interface BoardCell {
    id: number;
    name: string;
    /** Its first lane is a queue: its cards stand in rank order. */
    queue: boolean;
    lanes: [number, number];
    columns: [number, number];
    lane_ids: [number, number];
    column_ids: [number, number];
    wip_limit: number | null;
    count: number;
    wip: string;
    over: boolean;
    parts: BoardPart[];
}

/** The board of a space (`BoardView` of the server). */
export interface Board {
    space: { id: number; name: string };
    version: number;
    /** The version of the board's definition (#219). */
    definition_version: number;
    /** The labels of the column axis fields; empty for columns set up by hand. */
    axis: string[];
    columns: BoardColumn[];
    lanes: BoardLane[];
    cells: BoardCell[];
    may_move: boolean;
    may_manage: boolean;
}
