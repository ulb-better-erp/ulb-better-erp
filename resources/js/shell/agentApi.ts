// The private conversation with the agent (CHT-09.2, #855): its three commands and the shape of a message.
import { command } from '../http/command';

export interface AgentMessage {
    id: number;
    fromAgent: boolean;
    body: string;
    at: string;
}

export interface Conversation {
    messages: AgentMessage[];
    more: boolean;
}

/** The path of all three commands (show, send, clear). */
export const CONVERSATION_PATH = '/api/ai-agent/conversation';

/** The broadcast event of a new message on `users.{id}.agent`. */
export const AGENT_EVENT = '.agent.message';

export function channelOf(userId: number): string {
    return `users.${userId}.agent`;
}

/** The path that reads the newest page, or the page before the message `before`. */
export function showPath(before: number | null = null): string {
    return before === null ? CONVERSATION_PATH : `${CONVERSATION_PATH}?before=${before}`;
}

/** A message of the server's or a broadcast's shape (`from_agent`), or null when it does not have it. */
export function parseAgentMessage(value: unknown): AgentMessage | null {
    const raw = (value ?? {}) as Record<string, unknown>;
    if (
        !Number.isSafeInteger(raw.id) ||
        typeof raw.from_agent !== 'boolean' ||
        typeof raw.body !== 'string' ||
        typeof raw.at !== 'string'
    )
        return null;
    return { id: raw.id as number, fromAgent: raw.from_agent, body: raw.body, at: raw.at };
}

/** The conversation from the server's answer; messages of the wrong shape are left out. */
export function parseConversation(value: unknown): Conversation {
    const raw = (value ?? {}) as { messages?: unknown; more?: unknown };
    const messages = Array.isArray(raw.messages)
        ? raw.messages.flatMap((item: unknown) => {
              const message = parseAgentMessage(item);
              return message ? [message] : [];
          })
        : [];
    return { messages, more: raw.more === true };
}

/** Adds a message once, in id order (a live message may also come with the next reload). */
export function addAgentMessage(messages: AgentMessage[], message: AgentMessage): AgentMessage[] {
    if (messages.some((known) => known.id === message.id)) return messages;
    return [...messages, message].sort((a, b) => a.id - b.id);
}

/** Puts an older page in front, each message once. */
export function addOlderAgentMessages(current: Conversation, older: Conversation): Conversation {
    const shown = new Set(current.messages.map((message) => message.id));
    return {
        messages: [...older.messages.filter((message) => !shown.has(message.id)), ...current.messages],
        more: older.more,
    };
}

/** The newest page loaded again: older messages loaded before stay in front. */
export function refreshConversation(current: Conversation | null, newest: Conversation): Conversation {
    if (current === null || newest.messages.length === 0) return newest;
    const first = newest.messages[0].id;
    const older = current.messages.filter((message) => message.id < first);
    return older.length === 0 ? newest : { messages: [...older, ...newest.messages], more: current.more };
}

/** Whether the last message is the person's: the agent's answer is still to come. */
export function awaitsAnswer(messages: AgentMessage[]): boolean {
    const last = messages[messages.length - 1];
    return last !== undefined && !last.fromAgent;
}

export async function loadConversation(before: number | null = null): Promise<Conversation> {
    return parseConversation(await command('GET', showPath(before)));
}

/** Sends a text; the answer is the stored message (the agent's answer follows by broadcast or reload). */
export async function sendToAgent(text: string): Promise<AgentMessage> {
    const message = parseAgentMessage(await command('POST', CONVERSATION_PATH, { body: text }));
    if (message === null) throw new Error('unexpected answer');
    return message;
}

export async function clearConversation(): Promise<void> {
    await command('DELETE', CONVERSATION_PATH);
}
