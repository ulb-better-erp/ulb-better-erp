// German UI texts of `secondFactor` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Zweiter Faktor',
    intro: 'Der geschützte Bereich fragt einmal je Anmeldung nach dem Code aus Ihrer Authenticator-App.',
    code: 'Sechsstelliger Code',
    submit: 'Bestätigen',
    notEnrolled: 'Für Ihr Konto ist kein zweiter Faktor eingerichtet. Die Administration richtet ihn für Sie ein.',
    notAdmitted:
        'Ihr Konto ist für den geschützten Bereich nicht freigeschaltet. Die Administration vergibt dafür eine Rolle mit dem Recht „zones.v3.enter“.',
    logout: 'Abmelden',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        secondFactor: typeof texts;
    }
}
