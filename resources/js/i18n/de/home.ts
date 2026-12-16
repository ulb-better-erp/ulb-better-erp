// German UI texts of `home` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Start',
    welcome: 'Willkommen',
    intro: 'Oben ist die Suche, links finden Sie alles, was Ihnen zugewiesen ist. Rechts ist der Chat.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        home: typeof texts;
    }
}
