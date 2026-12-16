// German UI texts of `ui` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    busy: 'Wird gesendet …',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        ui: typeof texts;
    }
}
