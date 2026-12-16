// German UI texts of `ticketRouting` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Verteilung',
    holder: 'Bearbeitung',
    free: 'Noch niemand bearbeitet dieses Ticket.',
    mine: 'Sie bearbeiten dieses Ticket.',
    hidden: 'Jemand aus dem Team bearbeitet dieses Ticket.',
    heldBy: '{name} bearbeitet dieses Ticket.',
    take: 'Ticket übernehmen',
    release: 'Ticket zurückgeben',
    routeTo: 'An {space} weiterleiten',
    routed: 'Das Ticket liegt jetzt bei {space}.',
    targets: 'Weiterleiten an ein Team',
    suggestions: 'Vorschläge',
    suggestionSpace: 'Team: {space}',
    suggestionPerson: 'Person: {name}',
    pull: 'Nächstes Ticket ziehen',
    failed: 'Das hat nicht geklappt: {message}',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        ticketRouting: typeof texts;
    }
}
