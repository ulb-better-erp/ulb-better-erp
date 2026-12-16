// German UI texts of `references` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    openShort: 'Kurzinfo zu {ref} öffnen',
    openFull: 'Groß öffnen',
    close: 'Schließen',
    class: 'Vertraulichkeitsklasse {class}',
    links: 'Verknüpfungen',
    noLinks: 'Noch keine Verknüpfungen.',
    linkTo: 'Mit Eintrag verknüpfen (Nummer wie WI-405)',
    link: 'Verknüpfen',
    unlink: 'Verknüpfung mit {ref} entfernen',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        references: typeof texts;
    }
}
