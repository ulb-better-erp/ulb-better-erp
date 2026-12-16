// German UI texts of `legal` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    privacy: 'Datenschutzhinweise',
    imprint: 'Impressum',
    missing: 'Der Betreiber hat diesen Text noch nicht hinterlegt.',
    home: 'Zur Startseite',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        legal: typeof texts;
    }
}
