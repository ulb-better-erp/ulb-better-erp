import { t } from '../i18n';
import { Sketch, type SketchPoint } from '../ui/Sketch';
import { imageUrl, type Image, type Marker } from './types';

// An image of a requirement with its markers (issue 72, ANF-07): the canvas of `ui/Sketch` draws them,
// and the list below says in words what each one marks, so a screen reader hears it too.

export function markerText(marker: Marker): string {
    const shape = t(`requirements.shape.${marker.shape}`);
    return marker.label === '' ? shape : t('requirements.markerText', { shape, label: marker.label });
}

export default function Marked({
    image,
    spaceId,
    scale,
    pending = null,
    onPoint,
}: {
    image: Image;
    spaceId: number;
    scale: number;
    pending?: SketchPoint | null;
    onPoint?: (point: SketchPoint) => void;
}) {
    return (
        <figure className="mb-2 max-w-2xl">
            <Sketch
                src={imageUrl(spaceId, image.file_id)}
                description={image.alt}
                markers={image.markers}
                scale={scale}
                pending={pending}
                onPoint={onPoint}
            />
            {image.markers.length > 0 && (
                <figcaption className="text-sm">
                    <ol aria-label={t('requirements.markers')} className="flex flex-wrap gap-2">
                        {image.markers.map((marker, index) => (
                            <li key={index}>
                                {index + 1}. {markerText(marker)}
                            </li>
                        ))}
                    </ol>
                </figcaption>
            )}
        </figure>
    );
}
