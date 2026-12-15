import { readStored, type Store, writeStored } from '../shell/storage';

/**
 * How dense the cards of a board are (#284, BRD-04, design R1B): `normal` shows ID, title, state,
 * checklist progress and marks; `compact` only ID and title. The choice is remembered in the browser,
 * like the theme and the detail mode of work items.
 */
export type Density = 'normal' | 'compact';

export const DENSITY_KEY = 'ulb.board.density';

/** The remembered density; `normal` when none is remembered or the value is unknown. */
export function densityOf(store: Store | undefined): Density {
    return readStored(store, DENSITY_KEY) === 'compact' ? 'compact' : 'normal';
}

export function storeDensity(store: Store | undefined, density: Density): void {
    writeStored(store, DENSITY_KEY, density);
}
