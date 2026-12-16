import { describe, expect, it } from 'vitest';

import { arrowWings, pointIn } from './Sketch';

describe('sketch', () => {
    // req: ANF-07.1
    it('places a point per mille of the image and keeps it on the image', () => {
        const box = { left: 100, top: 50, width: 200, height: 100 };
        expect(pointIn(box, 200, 100, 1000)).toEqual({ x: 500, y: 500 });
        expect(pointIn(box, 0, 0, 1000)).toEqual({ x: 0, y: 0 });
        expect(pointIn(box, 999, 999, 1000)).toEqual({ x: 1000, y: 1000 });
        expect(pointIn({ left: 0, top: 0, width: 0, height: 0 }, 5, 5, 1000)).toEqual({ x: 0, y: 0 });
        expect(pointIn({ left: 0, top: 0, width: 10, height: 0 }, 5, 5, 1000)).toEqual({ x: 0, y: 0 });
    });

    // req: ANF-07.1
    it('puts the head of an arrow at its end, pointing back along it', () => {
        const [left, right] = arrowWings({ x: 0, y: 0 }, { x: 100, y: 0 }, 10);
        expect(left.x).toBeCloseTo(100 - 10 * Math.cos(Math.PI / 7));
        expect(right.x).toBeCloseTo(left.x);
        expect(left.y).toBeCloseTo(-right.y);
        expect(Math.abs(left.y)).toBeCloseTo(10 * Math.sin(Math.PI / 7));
    });
});
