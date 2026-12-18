import { describe, expect, it, vi } from 'vitest';

import { WORKER_URL, registerWorker } from './register';

describe('chat app service worker registration (CHT-11.1)', () => {
    // req: CHT-11.1
    it('registers the worker of the app with the scope of the app only', () => {
        const register = vi.fn().mockResolvedValue(undefined);
        registerWorker({ serviceWorker: { register } as unknown as ServiceWorkerContainer });
        expect(register).toHaveBeenCalledWith('/chat-app/sw.js', { scope: '/chat-app/' });
        expect(WORKER_URL).toBe('/chat-app/sw.js');
    });

    it('does nothing where the browser has no service workers, and survives a refused registration', async () => {
        expect(() => registerWorker({})).not.toThrow();
        const register = vi.fn().mockRejectedValue(new Error('refused'));
        registerWorker({ serviceWorker: { register } as unknown as ServiceWorkerContainer });
        await Promise.resolve();
    });
});
