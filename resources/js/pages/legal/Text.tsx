import { Head } from '@inertiajs/react';

import { t } from '../../i18n';
import LegalLinks, { IMPRINT_PATH, PRIVACY_PATH } from '../../shell/LegalLinks';
import ZoneBand from '../../shell/ZoneBand';
import { ActionLink } from '../../ui/controls';
import { primaryAction, sheet } from '../../ui/surfaces';

type Block = { kind: 'heading'; text: string } | { kind: 'paragraph'; lines: string[] };

/**
 * Privacy notice or imprint (#271): the organisation's own text from a file named by configuration, shown as
 * written (headings and paragraphs, line breaks kept), never as HTML.
 */
export default function Text({ which, blocks }: { which: 'privacy' | 'imprint'; blocks: Block[] }) {
    const title = t(which === 'privacy' ? 'legal.privacy' : 'legal.imprint');
    return (
        <>
            <Head title={title} />
            <ZoneBand />
            <div className="flex min-h-screen justify-center px-6 py-10">
                {/* The organisation's text and long German words ("Datenschutzhinweise") wrap at 320 CSS px (DS-LAY-04). */}
                <main className={`w-full max-w-2xl space-y-4 break-words hyphens-auto ${sheet}`}>
                    <h1 className="text-2xl font-semibold">{title}</h1>
                    {blocks.length === 0 ? <p data-ui-id="legal.missing">{t('legal.missing')}</p> : null}
                    {blocks.map((block, index) =>
                        block.kind === 'heading' ? (
                            <h2 key={index} className="pt-2 text-lg font-semibold">
                                {block.text}
                            </h2>
                        ) : (
                            <p key={index}>
                                {block.lines.map((line, at) => (
                                    <span key={at} className="block">
                                        {line}
                                    </span>
                                ))}
                            </p>
                        ),
                    )}
                    <ActionLink
                        uiId="legal.home"
                        label={t('legal.home')}
                        href="/"
                        className={`${primaryAction} inline-block px-4 py-2`}
                    />
                    <LegalLinks path={which === 'privacy' ? PRIVACY_PATH : IMPRINT_PATH} />
                </main>
            </div>
        </>
    );
}
