import { type FormEvent, useEffect, useState } from 'react';

import { command, CommandError } from '../http/command';
import { t } from '../i18n';
import { ActionAnchor, ActionButton, Alert, Field, Select } from '../ui/controls';
import { uiKey } from '../ui/registry';
import { primaryAction, sheet } from '../ui/surfaces';
import { type Chain as Loaded, type ChainItem, chainPath, workItemNumber } from './types';

const field =
    'mt-1 block w-full rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';
const muted = 'text-sm text-zinc-600 dark:text-zinc-400';
const mark = 'rounded bg-zinc-200 px-2 py-0.5 text-xs font-medium dark:bg-zinc-700';

/** A text field of a submitted form; `''` for a missing one. */
function text(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value : '';
}

/** A link when there is an address, else the text alone. */
function Linked({ uiId, href, label }: { uiId: string; href: string | null; label: string }) {
    if (href === null) return <span>{label}</span>;
    return (
        <ActionAnchor
            uiId={uiId}
            label={label}
            href={href}
            rel="noopener noreferrer"
            target="_blank"
            className="inline-block py-1 underline"
        >
            {label}
        </ActionAnchor>
    );
}

/** A linked work item: its stage, merge requests and every environment of its repository. */
function Item({ item }: { item: ChainItem }) {
    const key = uiKey(String(item.link_id));
    return (
        <>
            <Linked
                uiId={`requirements.chain-item:${key}`}
                href={item.web_url}
                label={t('requirements.chain.item', { ref: item.id, title: item.title })}
            />
            <span className={muted}>{t('requirements.chain.itemStage', { ref: item.id, stage: item.stage })}</span>
            {item.delivery.merge_requests.map((request) => (
                <Linked
                    key={request.iid}
                    uiId={`requirements.chain-request:${key}-${request.iid}`}
                    href={request.web_url}
                    label={t('requirements.chain.request', {
                        iid: String(request.iid),
                        title: request.title,
                        state: request.state,
                    })}
                />
            ))}
            {item.delivery.environments.length > 0 && (
                <ul aria-label={t('requirements.chain.environments', { ref: item.id })} className="flex flex-col">
                    {item.delivery.environments.map((environment) => (
                        <li key={environment.name}>
                            <Linked
                                uiId={`requirements.chain-environment:${key}-${uiKey(environment.name)}`}
                                href={environment.external_url}
                                label={t('requirements.chain.environment', {
                                    name: environment.name,
                                    state: environment.state,
                                })}
                            />
                            {environment.review_app_of !== null && (
                                <span className={muted}>
                                    {' '}
                                    {t('requirements.chain.reviewApp', { iid: String(environment.review_app_of) })}
                                </span>
                            )}
                        </li>
                    ))}
                </ul>
            )}
        </>
    );
}

// Where a requirement stands (issue 73, ANF-02, ANF-03): each section's stage in plain text, the work items
// it leads to with their merge requests and environments, and the feedback sent when a stage changed.
// Writers link and unlink work items; a submitter outside the team sees the stages and the feedback only.
export default function Chain({ requirementId }: { requirementId: number }) {
    const [chain, setChain] = useState<Loaded | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const path = chainPath(requirementId);

    useEffect(() => {
        let current = true;
        void command('GET', path)
            .then((loaded) => {
                if (current) setChain(loaded as Loaded);
            })
            .catch((failure: unknown) => {
                if (current) setError(failure instanceof CommandError ? failure.message : String(failure));
            });
        return () => {
            current = false;
        };
    }, [path]);

    if (chain === null) return error === null ? null : <Alert>{error}</Alert>;

    async function run(change: () => Promise<unknown>) {
        setBusy(true);
        setError(null);
        try {
            setChain((await change()) as Loaded);
        } catch (failure) {
            setError(failure instanceof CommandError ? failure.message : String(failure));
        }
        setBusy(false);
    }

    const add = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        void run(() =>
            command('POST', path, {
                section: text(data, 'section'),
                work_item_id: workItemNumber(text(data, 'item')),
            }),
        );
    };

    return (
        <section aria-labelledby="chain-title" className={`${sheet} mt-4 text-sm`}>
            <h2 id="chain-title" className="mb-2 text-lg font-semibold">
                {t('requirements.chain.title')}
            </h2>
            <ol aria-label={t('requirements.chain.title')} className="flex flex-col gap-3">
                {chain.sections.map((section) => (
                    <li key={section.key} className="flex flex-col gap-1">
                        <span className="font-semibold">
                            {t('requirements.chain.section', { key: section.key })} {section.heading}
                        </span>
                        <span className={`${mark} self-start`}>
                            {t('requirements.chain.stage', { stage: section.stage_label })}
                        </span>
                        {section.incomplete && <span className={muted}>{t('requirements.chain.incomplete')}</span>}
                        {section.environment !== null && (
                            <Linked
                                uiId={`requirements.chain-place:${uiKey(section.key)}`}
                                href={section.environment.url}
                                label={t('requirements.chain.place', { name: section.environment.name })}
                            />
                        )}
                        {section.items.map((item) => (
                            <div key={item.link_id} className="flex flex-col gap-1">
                                <Item item={item} />
                                {chain.may_write && (
                                    <ActionButton
                                        uiId={`requirements.chain-remove:${uiKey(String(item.link_id))}`}
                                        label={t('requirements.chain.remove', { ref: item.id, key: section.key })}
                                        disabledReason={busy ? t('ui.busy') : null}
                                        onPress={() => void run(() => command('DELETE', `${path}/${item.link_id}`))}
                                        className="self-start rounded-md border border-zinc-400 px-3 py-1"
                                    />
                                )}
                            </div>
                        ))}
                    </li>
                ))}
            </ol>
            {chain.feedback.length > 0 && (
                <>
                    <h3 className="mt-3 font-semibold">{t('requirements.chain.feedback')}</h3>
                    <ul aria-label={t('requirements.chain.feedback')} className="flex flex-col gap-1">
                        {chain.feedback.map((entry) => (
                            <li key={`${entry.at}-${entry.section}-${entry.text}`}>
                                {entry.text} <span className={muted}>{new Date(entry.at).toLocaleString('de-DE')}</span>
                            </li>
                        ))}
                    </ul>
                </>
            )}
            {error !== null && <Alert>{error}</Alert>}
            {chain.may_write && chain.sections.length > 0 && (
                <form onSubmit={add} className="mt-3 flex flex-col gap-3">
                    <label className="block">
                        {t('requirements.chain.sectionField')}
                        <Select
                            uiId="requirements.chain-section"
                            label={t('requirements.chain.sectionField')}
                            labelled
                            name="section"
                            options={chain.sections.map((section) => ({
                                value: section.key,
                                label: `${section.key} ${section.heading}`.trim(),
                            }))}
                            className={field}
                        />
                    </label>
                    <label className="block">
                        {t('requirements.chain.itemField')}
                        <Field
                            uiId="requirements.chain-work-item"
                            label={t('requirements.chain.itemField')}
                            labelled
                            name="item"
                            required
                            className={field}
                        />
                    </label>
                    <ActionButton
                        uiId="requirements.chain-add"
                        label={t('requirements.chain.add')}
                        type="submit"
                        disabledReason={busy ? t('ui.busy') : null}
                        className={`${primaryAction} self-start px-4 py-2`}
                    />
                </form>
            )}
        </section>
    );
}
