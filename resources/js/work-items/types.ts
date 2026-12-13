/** A work item as its card, short info and full page get it from the server (`ItemView` plus label). */
export interface WorkItemCard {
    id: string;
    number: number;
    org_unit_id: number;
    title: string;
    state: string;
    /** German: `offen` or `erledigt`. */
    state_label: string;
    sync_state: 'pending' | 'synced' | 'failed';
    project_id: number;
    iid: number | null;
    web_url: string | null;
    /** An open work item blocks it (cards only). */
    blocked?: boolean;
}
