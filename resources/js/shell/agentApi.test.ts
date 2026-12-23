import { describe, expect, it } from 'vitest';

import {
    addAgentMessage,
    addOlderAgentMessages,
    awaitsAnswer,
    channelOf,
    parseAgentMessage,
    parseConversation,
    refreshConversation,
    showPath,
    type AgentMessage,
} from './agentApi';

function message(id: number, fromAgent = false): AgentMessage {
    return { id, fromAgent, body: `Text ${id}`, at: '2026-12-23T06:00:00Z' };
}

const raw = (id: number, from_agent = false) => ({ id, from_agent, body: `Text ${id}`, at: '2026-12-23T06:00:00Z' });

describe('agent conversation api', () => {
    it('names the channel and the paths', () => {
        expect(channelOf(7)).toBe('users.7.agent');
        expect(showPath()).toBe('/api/ai-agent/conversation');
        expect(showPath(9)).toBe('/api/ai-agent/conversation?before=9');
    });

    it('reads a message of the server or a broadcast and refuses other shapes', () => {
        expect(parseAgentMessage(raw(1, true))).toEqual(message(1, true));
        expect(parseAgentMessage({ ...raw(1), id: 'x' })).toBeNull();
        expect(parseAgentMessage({ ...raw(1), from_agent: 'no' })).toBeNull();
        expect(parseAgentMessage({ ...raw(1), body: 3 })).toBeNull();
        expect(parseAgentMessage({ ...raw(1), at: null })).toBeNull();
        expect(parseAgentMessage(null)).toBeNull();
    });

    it('drops messages of the wrong shape from a page', () => {
        expect(parseConversation({ messages: [raw(1), { id: 'x' }], more: true })).toEqual({
            messages: [message(1)],
            more: true,
        });
        expect(parseConversation({ messages: 'no', more: 1 })).toEqual({ messages: [], more: false });
        expect(parseConversation(null)).toEqual({ messages: [], more: false });
    });

    it('adds a live message once and in id order', () => {
        const list = [message(1), message(3)];
        expect(addAgentMessage(list, message(2)).map((m) => m.id)).toEqual([1, 2, 3]);
        expect(addAgentMessage(list, message(3))).toBe(list);
    });

    it('puts an older page in front, each message once', () => {
        const current = { messages: [message(3), message(4)], more: true };
        const older = { messages: [message(2), message(3)], more: false };
        expect(addOlderAgentMessages(current, older)).toEqual({
            messages: [message(2), message(3), message(4)],
            more: false,
        });
    });

    it('keeps older messages in front when the newest page is loaded again', () => {
        const current = { messages: [message(1), message(2), message(3)], more: false };
        const newest = { messages: [message(3), message(4)], more: true };
        expect(refreshConversation(current, newest)).toEqual({
            messages: [message(1), message(2), message(3), message(4)],
            more: false,
        });
        expect(refreshConversation(null, newest)).toBe(newest);
        const empty = { messages: [], more: false };
        expect(refreshConversation(current, empty)).toBe(empty);
        expect(refreshConversation({ messages: [message(5)], more: true }, newest)).toBe(newest);
    });

    it('awaits an answer exactly while the last message is the persons', () => {
        expect(awaitsAnswer([])).toBe(false);
        expect(awaitsAnswer([message(1)])).toBe(true);
        expect(awaitsAnswer([message(1), message(2, true)])).toBe(false);
    });
});
