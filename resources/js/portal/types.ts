/** One section on the portal page: stage in plain words and where to see it (STK-01, STK-04). */
export interface PortalSection {
    key: string;
    heading: string;
    stage: string;
    environment: { name: string; url: string } | null;
}

/** One requirement on the portal page (STK-02, STK-05): never a ticket, board or work item. */
export interface PortalEntry {
    id: number;
    ref: string;
    title: string;
    url: string;
    why: string[];
    sections: PortalSection[];
}
