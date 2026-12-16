// German UI texts of `shell` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    navigation: 'Hauptnavigation',
    menu: 'Menü',
    closeMenu: 'Menü schließen',
    search: 'Suche',
    searchPlaceholder: 'Suchen …',
    searchSubmit: 'Suchen',
    home: 'Start',
    assigned: 'Mir zugewiesen',
    darkMode: 'Dunkles Design',
    signedInAs: 'Angemeldet als {name}',
    logout: 'Abmelden',
    zoneV3: 'V3 – geschützter Bereich',
    toZoneV3: 'Geschützter Bereich (V3)',
    toZoneN: 'Zurück zum normalen Bereich',
    spaces: 'Räume',
    changelog: 'Änderungen',
    changelogNew: 'Neue Einträge',
    accessibility: 'Barrierefreiheit',
    privacy: 'Datenschutz',
    imprint: 'Impressum',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        shell: typeof texts;
    }
}
