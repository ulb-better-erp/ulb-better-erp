// German UI texts of `v4` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    flag: 'möglicherweise V4',
    flagHint:
        'Enthält dieser Eintrag Daten, die wir nicht verarbeiten dürfen (V4)? Dann markieren Sie ihn. Er wird sofort ausgeblendet, auch für Sie, bis die Prüfung entscheidet.',
    confirm: 'Markieren und ausblenden',
    cancel: 'Abbrechen',
    title: 'Prüfung „möglicherweise V4“',
    empty: 'Kein Eintrag ist markiert.',
    flaggedAt: 'Markiert am {at}',
    hiddenForReviewer: 'Inhalt für Sie nicht sichtbar',
    delete: '{ref} löschen',
    lower: '{ref} auf {class} senken',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        v4: typeof texts;
    }
}
