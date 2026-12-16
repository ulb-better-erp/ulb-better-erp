// German UI texts of `error` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Fehler {status}',
    forbidden: 'Dafür fehlen Ihnen die Rechte.',
    notFound: 'Diese Seite gibt es nicht.',
    expired: 'Die Seite ist abgelaufen. Bitte laden Sie sie neu.',
    tooMany: 'Zu viele Anfragen in kurzer Zeit. Bitte warten Sie einen Moment.',
    unavailable: 'Der Dienst ist gerade nicht erreichbar. Bitte versuchen Sie es später noch einmal.',
    other: 'Etwas ist schiefgegangen. Bitte versuchen Sie es noch einmal.',
    home: 'Zur Startseite',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        error: typeof texts;
    }
}
