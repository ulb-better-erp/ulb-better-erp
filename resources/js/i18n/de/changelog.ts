// German UI texts of `changelog` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Änderungen',
    current: 'Sie nutzen Version {version}. Hier steht, was sich geändert hat und warum.',
    development:
        'Diese Installation ist ein Entwicklungsstand ohne veröffentlichte Version. Hier steht, was sich geändert hat und warum.',
    empty: 'Noch keine Änderungen.',
    coming: 'Noch nicht veröffentlicht',
    version: 'Version {version}',
    versionWithDate: 'Version {version} – {date}',
    kindNew: 'Neu',
    kindChanged: 'Geändert',
    kindFixed: 'Behoben',
    why: 'Warum:',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        changelog: typeof texts;
    }
}
