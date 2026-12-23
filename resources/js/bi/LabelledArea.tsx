import type { TextKey } from '../i18n';
import { t } from '../i18n';
import { TextArea } from '../ui/controls';
import { field } from './pipelineStyles';

interface Props {
    uiId: string;
    text: TextKey;
    value: string;
    rows: number;
    readOnly: boolean;
    /** SQL and code: a fixed-width font and no spelling marks. */
    mono?: boolean;
    onChange: (value: string) => void;
}

/** A multi-line field with its label beside it (`for`), so its name is the label alone, not also its text. */
export default function LabelledArea({ uiId, text, value, rows, readOnly, mono = false, onChange }: Props) {
    const id = `field-${uiId.replace(/[^a-z0-9]+/gi, '-')}`;
    return (
        <div className="mb-4 text-sm">
            <label htmlFor={id}>{t(text)}</label>
            <TextArea
                id={id}
                uiId={uiId}
                label={t(text)}
                labelled
                rows={rows}
                spellCheck={!mono}
                value={value}
                readOnly={readOnly}
                onChange={(event) => onChange(event.target.value)}
                className={mono ? `${field} font-mono` : field}
            />
        </div>
    );
}
