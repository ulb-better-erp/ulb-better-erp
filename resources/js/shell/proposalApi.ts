// The agent's proposal cards (CHT-09.4, #826): the three commands and the shape of a card.
import { command } from '../http/command';

export type CardState = 'pending' | 'confirmed' | 'failed' | 'rejected' | 'expired';

export interface Card {
    id: number;
    command: string;
    description: string;
    input: Record<string, unknown>;
    state: CardState;
    status: number | null;
    mine: boolean;
    canDecide: boolean;
    canReject: boolean;
    /** Unix seconds after which a waiting card is expired. */
    expiresAt: number;
}

const STATES: readonly string[] = ['pending', 'confirmed', 'failed', 'rejected', 'expired'];

export const PROPOSALS_PATH = '/api/ai-agent/proposals';

/** The path that lists the cards of a space, or of the private conversation without one. */
export function listPath(space: number | null): string {
    return space === null ? PROPOSALS_PATH : `${PROPOSALS_PATH}?space=${space}`;
}

export function decidePath(decision: 'confirm' | 'reject'): string {
    return `${PROPOSALS_PATH}/${decision}`;
}

/** A card of the server's shape, or null when it does not have it. */
export function parseCard(value: unknown): Card | null {
    const raw = (value ?? {}) as Record<string, unknown>;
    const input = raw.input;
    if (
        !Number.isSafeInteger(raw.id) ||
        typeof raw.command !== 'string' ||
        typeof raw.state !== 'string' ||
        !STATES.includes(raw.state) ||
        typeof raw.input !== 'object' ||
        input === null ||
        Array.isArray(input) ||
        typeof raw.mine !== 'boolean' ||
        typeof raw.can_decide !== 'boolean' ||
        typeof raw.can_reject !== 'boolean' ||
        !Number.isSafeInteger(raw.expires_at)
    )
        return null;
    return {
        id: raw.id as number,
        command: raw.command,
        description: typeof raw.description === 'string' ? raw.description : '',
        input: input as Record<string, unknown>,
        state: raw.state as CardState,
        status: Number.isSafeInteger(raw.status) ? (raw.status as number) : null,
        mine: raw.mine,
        canDecide: raw.can_decide,
        canReject: raw.can_reject,
        expiresAt: raw.expires_at as number,
    };
}

/** The cards of an answer; cards of the wrong shape are left out. */
export function parseCards(value: unknown): Card[] {
    const raw = (value ?? {}) as { cards?: unknown };
    return Array.isArray(raw.cards)
        ? raw.cards.flatMap((item: unknown) => {
              const card = parseCard(item);
              return card ? [card] : [];
          })
        : [];
}

/** An argument value as the card shows it: text as it is, anything else as JSON. */
export function shownValue(value: unknown): string {
    return typeof value === 'string' ? value : JSON.stringify(value);
}

export async function loadCards(space: number | null): Promise<Card[]> {
    return parseCards(await command('GET', listPath(space)));
}

export async function decide(decision: 'confirm' | 'reject', id: number): Promise<void> {
    await command('POST', decidePath(decision), { id });
}
