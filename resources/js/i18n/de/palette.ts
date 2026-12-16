// German UI texts of `palette` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    open: 'Befehle',
    keys: 'Strg+K',
    keysMac: 'Cmd+K',
    title: 'Befehle und Suche',
    query: 'Befehl, Seite oder Eintrag suchen',
    placeholder: 'Suchen … (mit > nur Befehle)',
    results: 'Ergebnisse',
    commands: 'Befehle',
    pages: 'Seiten',
    items: 'Einträge',
    on: 'an',
    off: 'aus',
    count: '{count} Ergebnisse',
    none: 'Keine Ergebnisse',
    failed: 'Die Einträge konnten nicht geladen werden; Befehle und Seiten sind da.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        palette: typeof texts;
    }
}
