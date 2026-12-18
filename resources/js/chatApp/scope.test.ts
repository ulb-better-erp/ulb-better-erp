import { describe, expect, it } from 'vitest';

import { APP_PATH, inChatApp } from './scope';

const origin = 'https://erp.example';

describe('chat app scope (CHT-11.2)', () => {
    // req: CHT-11.2
    it('keeps only the chat app inside the window; the platform and other sites open in the browser', () => {
        expect(inChatApp('/chat-app', origin)).toBe(true);
        expect(inChatApp('/chat-app/', origin)).toBe(true);
        expect(inChatApp(`${origin}/chat-app/x?y=1`, origin)).toBe(true);
        expect(inChatApp('/work-items/405', origin)).toBe(false);
        expect(inChatApp('/', origin)).toBe(false);
        // A path that only starts with the same letters is another page.
        expect(inChatApp('/chat-application', origin)).toBe(false);
        expect(inChatApp('/chat/spaces/1', origin)).toBe(false);
        // Same path on another origin is not the app.
        expect(inChatApp('https://evil.example/chat-app', origin)).toBe(false);
        expect(inChatApp('http://[', origin)).toBe(false);
    });

    it('names the path of the manifest', () => {
        expect(APP_PATH).toBe('/chat-app');
    });
});
