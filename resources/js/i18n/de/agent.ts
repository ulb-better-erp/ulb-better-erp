// German UI texts of `agent` (UX-06): the private conversation with the agent (CHT-09.2).
const texts = {
    title: 'Gespräch mit dem Agenten',
    open: 'Agent',
    back: 'Zurück zum Raumchat',
    intro: 'Nur Sie lesen dieses Gespräch. Der Agent darf nur, was Sie dürfen, und ändert nichts ohne Ihre Zustimmung.',
    empty: 'Noch keine Nachrichten. Fragen Sie den Agenten etwas.',
    loading: 'Lädt …',
    loadFailed: 'Das Gespräch konnte nicht geladen werden.',
    off: 'Der Agent ist nicht eingeschaltet.',
    message: 'Nachricht an den Agenten',
    send: 'Senden',
    waiting: 'Der Agent antwortet …',
    older: 'Ältere Nachrichten laden',
    you: 'Sie',
    agent: 'Agent',
    clear: 'Gespräch löschen',
    clearConfirm: 'Gespräch endgültig löschen',
    clearCancel: 'Abbrechen',
    cleared: 'Das Gespräch ist gelöscht.',
    proposals: 'Vorschläge des Agenten',
    proposalsIntro:
        'Der Agent ändert nichts selbst. Ein Vorschlag läuft erst, wenn eine berechtigte Person ihn bestätigt.',
    confirm: 'Bestätigen',
    reject: 'Ablehnen',
    pending: 'Wartet auf Bestätigung',
    confirmed: 'Bestätigt und ausgeführt',
    failed: 'Fehlgeschlagen (Status {status})',
    rejected: 'Abgelehnt',
    expired: 'Abgelaufen',
    arguments: 'Werte',
    decideFailed: 'Das ging nicht: {reason}',
};
export default texts;

declare module '../texts' {
    interface Texts {
        agent: typeof texts;
    }
}
