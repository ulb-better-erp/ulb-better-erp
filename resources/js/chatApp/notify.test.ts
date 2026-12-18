import { describe, expect, it } from 'vitest';

import type { Mention } from '../shell/chatMentions';
import { fresh, permissionOf, remember } from './notify';

function mention(id: number, read = false): Mention {
    return { id, spaceId: 1, space: 'Raum', read, message: { id, author: 'A', body: 'hi' } as Mention['message'] };
}

describe('chat app notifications (CHT-11.4)', () => {
    // req: CHT-11.4
    it('raises one only for an unread mention that arrived after the app opened', () => {
        // The first load only remembers: opening the app is quiet.
        expect(fresh(null, [mention(1), mention(2)])).toEqual([]);
        const known = remember([mention(1), mention(2)]);
        expect(fresh(known, [mention(1), mention(2)])).toEqual([]);
        expect(fresh(known, [mention(3), mention(1)]).map((entry) => entry.id)).toEqual([3]);
        // Read elsewhere in the meantime: no notification.
        expect(fresh(known, [mention(4, true)])).toEqual([]);
    });

    it('asks nothing where the browser has no notifications and reports the choice made', () => {
        expect(permissionOf(undefined)).toBe('unsupported');
        expect(permissionOf({ permission: 'default' })).toBe('default');
        expect(permissionOf({ permission: 'granted' })).toBe('granted');
        expect(permissionOf({ permission: 'denied' })).toBe('denied');
    });
});
