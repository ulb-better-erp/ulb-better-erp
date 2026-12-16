// German UI texts of `ticketHandling` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    status: {
        new: 'neu',
        open: 'in Arbeit',
        waiting: 'wartet',
        resolved: 'gelöst',
        closed: 'geschlossen',
    },
    statusGroup: 'Status setzen',
    setStatus: 'Status auf „{status}“ setzen',
    deadline: 'Frist',
    noDeadline: 'keine Frist',
    deadlineSla: 'Frist {at} (aus dem SLA)',
    deadlineManual: 'Frist {at} (von Hand)',
    overdue: 'überfällig',
    deadlineField: 'Frist von Hand',
    deadlineFormat: 'TT.MM.JJJJ HH:MM',
    deadlineInvalid: 'Die Frist ist kein gültiges Datum; bitte als TT.MM.JJJJ HH:MM angeben.',
    deadlineSave: 'Frist speichern',
    deadlineClear: 'Frist von Hand entfernen',
    internal: 'Interne Notiz',
    internalHint: 'Nur das Serviceteam liest interne Notizen; die anfragende Person nie.',
    asNote: 'Als interne Notiz schreiben',
    sendNote: 'Notiz speichern',
    textBlocks: 'Textbausteine',
    insert: 'Textbaustein „{title}“ einfügen',
    manageTextBlocks: 'Textbausteine verwalten',
    pageTitle: 'Textbausteine – {space}',
    intro: 'Vorbereitete Antworten des Teams. Platzhalter werden beim Einfügen für das Ticket ausgefüllt:',
    none: 'Noch keine Textbausteine.',
    title: 'Titel',
    body: 'Text',
    add: 'Textbaustein anlegen',
    save: 'Änderungen speichern',
    edit: '„{title}“ bearbeiten',
    remove: '„{title}“ löschen',
    newBlock: 'Neuer Textbaustein',
    back: 'Zurück zur Ticketliste',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        ticketHandling: typeof texts;
    }
}
