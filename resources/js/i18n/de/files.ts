// German UI texts of `files` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Dateien – {space}',
    list: 'Dateien',
    empty: 'Noch keine Dateien.',
    sortBy: 'Sortieren nach',
    sort: {
        name: 'Name',
        newest: 'Neueste zuerst',
        largest: 'Größte zuerst',
    },
    origin: {
        upload: 'Hochgeladen',
        workItem: 'Arbeitspaket',
        wiki: 'Wiki',
        chat: 'Chat',
        ticket: 'Ticket',
    },
    download: '{name} herunterladen',
    details: 'Details zu {name}',
    size: 'Größe',
    type: 'Typ',
    uploadedBy: 'Hochgeladen von',
    uploadedAt: 'Hochgeladen am',
    unknownUser: 'gelöschtes Konto',
    somePerson: 'eine Person',
    upload: 'Datei hochladen',
    choose: 'Datei wählen (höchstens {max})',
    submit: 'Hochladen',
    noRight: 'Zum Hochladen fehlt Ihnen das Recht „files.upload“ für dieses Team.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        files: typeof texts;
    }
}
