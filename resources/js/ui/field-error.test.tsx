import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';

import { Field, FieldError, Select, TextArea } from './controls';

// DS-FRM-02 (#228): a field with an error names its message, the message comes from FieldError.

describe('Field and FieldError', () => {
    it('links a field with an error to its message', () => {
        const html = renderToStaticMarkup(
            <>
                <Field uiId="test.code" label="Code" error="Der Code ist falsch." errorId="code-error" name="code" />
                <FieldError id="code-error" error="Der Code ist falsch." />
            </>,
        );
        expect(html).toContain('aria-invalid="true"');
        expect(html).toContain('aria-describedby="code-error"');
        expect(html).toMatch(/<p id="code-error" role="alert"[^>]*>Der Code ist falsch\.<\/p>/);
    });

    it('a field without an error neither describes nor invalidates, and FieldError renders nothing', () => {
        const html = renderToStaticMarkup(
            <>
                <Field uiId="test.code" label="Code" error={null} errorId="code-error" name="code" />
                <FieldError id="code-error" error={null} />
            </>,
        );
        expect(html).not.toContain('aria-describedby');
        expect(html).not.toContain('aria-invalid');
        expect(html).not.toContain('role="alert"');
    });

    it('refuses a field that shows an error without the id of its message', () => {
        const props = { uiId: 'test.code', label: 'Code', error: 'Falsch.', errorId: '' };
        expect(() => renderToStaticMarkup(<Field {...props} />)).toThrow(/without the id of its FieldError/);
    });
});

describe('every field control links its error', () => {
    it('TextArea names its FieldError like Field', () => {
        const html = renderToStaticMarkup(
            <TextArea uiId="test.body" label="Text" error="Zu lang." errorId="body-error" name="body" />,
        );
        expect(html).toContain('aria-invalid="true"');
        expect(html).toContain('aria-describedby="body-error"');
    });

    it('TextArea refuses an error without the id of its message', () => {
        const props = { uiId: 'test.body', label: 'Text', error: 'Zu lang.', errorId: '' };
        expect(() => renderToStaticMarkup(<TextArea {...props} />)).toThrow(/without the id of its FieldError/);
    });

    it('Select names its FieldError like Field', () => {
        const options = [{ value: 'V1', label: 'V1' }];
        const html = renderToStaticMarkup(
            <Select uiId="test.class" label="Klasse" options={options} error="Fehlt." errorId="class-error" />,
        );
        expect(html).toContain('aria-invalid="true"');
        expect(html).toContain('aria-describedby="class-error"');
        expect(html).toContain('<option value="V1">V1</option>');
    });

    it('Select refuses an error without the id of its message', () => {
        const props = { uiId: 'test.class', label: 'Klasse', options: [], error: 'Fehlt.', errorId: '' };
        expect(() => renderToStaticMarkup(<Select {...props} />)).toThrow(/without the id of its FieldError/);
    });
});
