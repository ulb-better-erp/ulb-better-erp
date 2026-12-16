import { describe, expect, it } from 'vitest';

import {
    blocksPath,
    categoryPath,
    deadlinePath,
    fromLocalInput,
    insertText,
    isStatus,
    notePath,
    renderPath,
    statusPath,
    toLocalInput,
} from './handling';

describe('ticket handling', () => {
    it('builds the command paths', () => {
        expect(statusPath(3)).toBe('/api/tickets/3/status');
        expect(deadlinePath(3)).toBe('/api/tickets/3/deadline');
        expect(categoryPath(3)).toBe('/api/tickets/3/category');
        expect(notePath(3)).toBe('/api/tickets/3/notes');
        expect(renderPath(3, 9)).toBe('/api/tickets/3/text-blocks/9');
        expect(blocksPath(7)).toBe('/api/spaces/7/ticket-text-blocks');
        expect(blocksPath(7, 9)).toBe('/api/spaces/7/ticket-text-blocks/9');
    });

    it('knows the statuses', () => {
        expect(isStatus('waiting')).toBe(true);
        expect(isStatus('erledigt')).toBe(false);
    });

    it('converts deadlines between the field and RFC 3339', () => {
        expect(toLocalInput(null)).toBe('');
        expect(toLocalInput('kaputt')).toBe('');
        expect(fromLocalInput('  ')).toBeNull();
        expect(fromLocalInput('morgen')).toBeUndefined();
        expect(fromLocalInput('31.02.2026 10:00')).toBeUndefined();
        expect(fromLocalInput('10.12.2026 24:00')).toBeUndefined();
        const local = toLocalInput('2026-12-10T09:30:00Z');
        expect(local).toMatch(/^1\d\.12\.2026 \d\d:30$/);
        expect(fromLocalInput(local)).toBe('2026-12-10T09:30:00Z');
        const day = fromLocalInput('5.1.2027');
        expect(day).toBe(new Date(2027, 0, 5).toISOString().replace('.000Z', 'Z'));
    });

    it('inserts a text block after what is written', () => {
        expect(insertText('', 'Hallo')).toBe('Hallo');
        expect(insertText('  \n', 'Hallo')).toBe('Hallo');
        expect(insertText('Erst das.\n', 'Hallo')).toBe('Erst das.\n\nHallo');
    });
});
