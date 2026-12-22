// German UI texts of `references` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    openShort: 'Kurzinfo zu {ref} öffnen',
    openFull: 'Groß öffnen',
    close: 'Schließen',
    class: 'Vertraulichkeitsklasse {class}',
    links: 'Verknüpfungen',
    noLinks: 'Noch keine Verknüpfungen.',
    linkTo: 'Mit Eintrag verknüpfen (Nummer wie WI-405)',
    link: 'Verknüpfen',
    unlink: 'Verknüpfung mit {ref} entfernen',
    proposal: 'Vorschlag {class}: Der Text enthält personenbezogene Daten ({kinds}).',
    proposalNotHere: 'Hier ist {class} nicht zulässig: Bitte die Daten aus dem Text entfernen.',
    proposalAccept: 'Als {class} einstufen',
    proposalDismiss: 'Vorschlag verwerfen',
    kindName: 'Name',
    kindMatriculation: 'Matrikelnummer',
    kindMail: 'E-Mail-Adresse',
    kindBirthDate: 'Geburtsdatum',
    kindIban: 'IBAN',
    aiHelps: 'KI darf hier helfen: {models}',
    aiNone: 'keine KI freigegeben: {reference} ist {class}, die höchste Freigabe eines Modells ist {highest}',
    aiNoModel: 'keine KI freigegeben: {reference} ist {class}, kein Modell angebunden',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        references: typeof texts;
    }
}
