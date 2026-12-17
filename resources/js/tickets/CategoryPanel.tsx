import { router } from '@inertiajs/react';
import { useEffect, useState } from 'react';

import { command } from '../http/command';
import { t } from '../i18n';
import { apiPath, type Category } from '../sla/form';
import { ActionButton, Alert, Select } from '../ui/controls';
import { primaryAction } from '../ui/surfaces';
import { categoryPath } from './handling';

export interface TicketCategory {
    id: number;
    name: string;
    sla_text: string;
}

const input = 'mt-1 block rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-600 dark:bg-zinc-900';

/**
 * The category of a ticket from the central catalog (issue 47, TKT-07): it sets the SLA deadline and the flow the
 * ticket starts on. Chosen, then set with the button, so a choice alone changes nothing (WCAG 3.2.2).
 */
export default function CategoryPanel({ ticketId, category }: { ticketId: number; category: TicketCategory | null }) {
    const [choices, setChoices] = useState<Category[]>([]);
    const [chosen, setChosen] = useState(category === null ? '' : String(category.id));
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        let current = true;
        void command('GET', apiPath())
            .then((answer) => {
                if (current) setChoices((answer as { categories: Category[] }).categories);
            })
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, []);

    async function save() {
        setBusy(true);
        setError(null);
        try {
            await command('PUT', categoryPath(ticketId), { category_id: chosen === '' ? null : Number(chosen) });
            router.reload();
        } catch (failure) {
            setError(t('tickets.failed', { message: (failure as Error).message }));
        }
        setBusy(false);
    }

    return (
        <section aria-label={t('sla.ticketCategory')} className="mb-6 flex flex-col gap-2">
            <div className="flex flex-wrap items-end gap-2">
                <label className="block text-sm">
                    {t('sla.ticketCategory')}
                    <Select
                        uiId="tickets.category"
                        label={t('sla.ticketCategory')}
                        labelled
                        options={[
                            { value: '', label: t('sla.noCategory') },
                            ...choices.map((choice) => ({ value: String(choice.id), label: choice.name })),
                        ]}
                        value={chosen}
                        onChange={(event) => setChosen(event.target.value)}
                        className={input}
                    />
                </label>
                <ActionButton
                    uiId="tickets.category-save"
                    label={t('sla.setCategory')}
                    disabledReason={busy ? t('ui.busy') : null}
                    onPress={() => void save()}
                    className={`${primaryAction} px-4 py-2`}
                />
            </div>
            {category !== null && <p>{t('sla.ticketCategoryHint', { sla: category.sla_text })}</p>}
            {error !== null && <Alert>{error}</Alert>}
        </section>
    );
}
