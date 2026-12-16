// German UI texts of `login` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Anmelden',
    oidc: 'Mit dem Organisationskonto anmelden',
    or: 'oder mit einem lokalen Konto',
    email: 'E-Mail-Adresse',
    password: 'Passwort',
    submit: 'Anmelden',
    none: 'Die Anmeldung ist nicht eingerichtet. Bitte wenden Sie sich an die Administration.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        login: typeof texts;
    }
}
