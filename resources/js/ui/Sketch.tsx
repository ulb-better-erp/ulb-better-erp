import { useEffect, useRef, type MouseEvent } from 'react';

/**
 * An image with markers drawn over it (ANF-07, issue 72): arrows, circles and rectangles from numbers per
 * mille of the image, painted on a canvas together with the image, so no markup of the document reaches
 * the page and the markers stay in place at any width. The canvas is one image for assistive technology
 * (`role="img"` with the image's description); the page lists the markers as text beside it.
 *
 * With `onPoint` a click places a point per mille. It is a shortcut for the pointer only: every marker can
 * also be entered with the editor's fields, which the AI bridge drives.
 */

export interface SketchPoint {
    x: number;
    y: number;
}

export interface SketchMarker {
    shape: 'arrow' | 'circle' | 'rect';
    from: SketchPoint;
    to: SketchPoint;
    label: string;
}

const COLOUR = '#dc2626';

/** The two wings of an arrow's head at `to`, `head` long. */
export function arrowWings(from: SketchPoint, to: SketchPoint, head: number): [SketchPoint, SketchPoint] {
    const angle = Math.atan2(to.y - from.y, to.x - from.x);
    const wing = (side: number) => {
        const a = angle + Math.PI - side * (Math.PI / 7);
        return { x: to.x + head * Math.cos(a), y: to.y + head * Math.sin(a) };
    };
    return [wing(1), wing(-1)];
}

/** A point per mille of a box from a pointer position in it, kept on the image. */
export function pointIn(
    box: { left: number; top: number; width: number; height: number },
    clientX: number,
    clientY: number,
    scale: number,
): SketchPoint {
    const clamp = (value: number) => Math.min(scale, Math.max(0, Math.round(value)));
    if (box.width <= 0 || box.height <= 0) return { x: 0, y: 0 };
    return {
        x: clamp(((clientX - box.left) / box.width) * scale),
        y: clamp(((clientY - box.top) / box.height) * scale),
    };
}

function paint(
    context: CanvasRenderingContext2D,
    image: HTMLImageElement,
    markers: SketchMarker[],
    pending: SketchPoint | null,
    scale: number,
) {
    const { width, height } = context.canvas;
    const at = (point: SketchPoint) => ({ x: (point.x / scale) * width, y: (point.y / scale) * height });
    context.drawImage(image, 0, 0, width, height);
    context.strokeStyle = COLOUR;
    context.fillStyle = COLOUR;
    context.lineWidth = Math.max(2, width / 160);
    context.font = `bold ${Math.max(12, Math.round(width / 40))}px sans-serif`;
    for (const marker of markers) {
        const from = at(marker.from);
        const to = at(marker.to);
        context.beginPath();
        if (marker.shape === 'arrow') {
            const [left, right] = arrowWings(from, to, Math.max(10, width / 30));
            context.moveTo(from.x, from.y);
            context.lineTo(to.x, to.y);
            context.moveTo(left.x, left.y);
            context.lineTo(to.x, to.y);
            context.lineTo(right.x, right.y);
        } else if (marker.shape === 'circle') {
            context.ellipse(
                (from.x + to.x) / 2,
                (from.y + to.y) / 2,
                Math.abs(to.x - from.x) / 2,
                Math.abs(to.y - from.y) / 2,
                0,
                0,
                2 * Math.PI,
            );
        } else {
            context.rect(
                Math.min(from.x, to.x),
                Math.min(from.y, to.y),
                Math.abs(to.x - from.x),
                Math.abs(to.y - from.y),
            );
        }
        context.stroke();
        if (marker.label !== '') context.fillText(marker.label, from.x + 4, from.y - 4);
    }
    if (pending !== null) {
        const point = at(pending);
        context.beginPath();
        context.arc(point.x, point.y, Math.max(4, width / 100), 0, 2 * Math.PI);
        context.fill();
    }
}

export function Sketch({
    src,
    description,
    markers,
    scale,
    pending = null,
    onPoint,
}: {
    src: string;
    /** What the image shows; its accessible name. */
    description: string;
    markers: SketchMarker[];
    scale: number;
    pending?: SketchPoint | null;
    onPoint?: (point: SketchPoint) => void;
}) {
    const ref = useRef<HTMLCanvasElement>(null);
    useEffect(() => {
        const image = new Image();
        let current = true;
        image.onload = () => {
            const canvas = ref.current;
            const context = canvas?.getContext('2d');
            if (!current || canvas === null || context === null || context === undefined) return;
            canvas.width = image.naturalWidth;
            canvas.height = image.naturalHeight;
            paint(context, image, markers, pending, scale);
        };
        image.src = src;
        return () => {
            current = false;
        };
    }, [src, markers, pending, scale]);
    const click = (event: MouseEvent<HTMLCanvasElement>) => {
        if (onPoint === undefined) return;
        onPoint(pointIn(event.currentTarget.getBoundingClientRect(), event.clientX, event.clientY, scale));
    };
    return (
        <canvas
            ref={ref}
            role="img"
            aria-label={description}
            className="block w-full"
            onClick={onPoint === undefined ? undefined : click}
        />
    );
}
