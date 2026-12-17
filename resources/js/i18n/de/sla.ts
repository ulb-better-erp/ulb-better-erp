// German UI texts of `sla` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Kategorien und SLAs',
    intro: 'Der zentrale Katalog der Anfragekategorien: welcher Ablauf für die Anfragen einer Kategorie gilt und bis wann sie erledigt sein sollen.',
    list: 'Kategorien',
    empty: 'Noch keine Kategorien.',
    flow: 'Ablauf: {workflow}',
    deadline: 'Frist: {sla}',
    defaultWorkflow: 'Standardablauf für Anfragen',
    new: 'Neue Kategorie',
    edit: 'Kategorie „{name}“ ändern',
    editOne: '{name} ändern',
    removeOne: '{name} entfernen',
    change: 'Ändern',
    remove: 'Entfernen',
    name: 'Name',
    workflow: 'Ablauf',
    hours: 'Zeit bis zur Erledigung (Stunden)',
    clock: 'Die Zeit läuft',
    serviceHours: 'nur in den Servicezeiten',
    always: 'rund um die Uhr',
    days: 'Servicetage',
    daySets: {
        weekdays: 'Montag bis Freitag',
        six: 'Montag bis Samstag',
        all: 'jeden Tag',
    },
    from: 'Servicezeit ab (z. B. 8:00)',
    to: 'Servicezeit bis (z. B. 16:00)',
    holidays: 'Feiertage (z. B. 24.12.2026, eine pro Zeile oder mit Komma)',
    save: 'Speichern',
    cancel: 'Abbrechen',
    failed: 'Nicht gespeichert: {message}',
    problem: {
        hours: 'Bitte die Zeit bis zur Erledigung als positive Zahl angeben.',
        time: 'Bitte die Servicezeiten als Uhrzeit wie 8:00 angeben.',
        holiday: '„{entry}“ ist kein Datum. Bitte wie 24.12.2026 angeben.',
    },
    ticketCategory: 'Kategorie',
    noCategory: 'keine Kategorie',
    ticketCategoryHint: 'Die Kategorie bestimmt Ablauf und Frist: {sla}',
    setCategory: 'Kategorie setzen',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        sla: typeof texts;
    }
}
