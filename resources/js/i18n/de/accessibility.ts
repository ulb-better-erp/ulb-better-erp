// German UI texts of `accessibility` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Erklärung zur Barrierefreiheit',
    intro: 'Diese Plattform soll für alle Menschen nutzbar sein. Grundlage sind die Barrierefreie-Informationstechnik-Verordnung Nordrhein-Westfalen (BITV NRW), die europäische Norm EN 301 549 V4.1.1 und die Web Content Accessibility Guidelines (WCAG) 2.2, Stufe AA.',
    statusHeading: 'Stand der Vereinbarkeit',
    status: 'Die Plattform ist teilweise mit diesen Anforderungen vereinbar. Jede Seite wird bei jeder Änderung automatisch geprüft: Kontraste im hellen und dunklen Design, Bedienung mit der Tastatur, sichtbarer und nicht verdeckter Fokus, Größe der Schaltflächen, Darstellung bei 320 Pixel Breite, vergrößerte Textabstände, erzwungene Farben und reduzierte Bewegung. Eine Prüfung durch Menschen, die mit Hilfsmitteln arbeiten, steht noch aus.',
    gapsHeading: 'Noch nicht automatisch geprüft',
    gapsIntro: 'Diese Anforderungen der WCAG 2.2 werden bisher nur bei der Durchsicht geprüft oder sind noch offen:',
    created: 'Diese Erklärung wurde am 10.12.2026 erstellt. Sie wird mit jeder Änderung der Prüfungen aktualisiert.',
    feedbackHeading: 'Barrieren melden',
    feedback:
        'Ein Formular, mit dem Sie Barrieren direkt auf der Plattform melden, folgt mit der Ticketfunktion. Bis dahin wenden Sie sich bitte an die Stelle, die Ihnen den Zugang gegeben hat.',
    enforcementHeading: 'Schlichtung',
    enforcement:
        'Wenn Sie auf eine Meldung keine zufriedenstellende Antwort erhalten, können Sie sich an die Ombudsstelle für barrierefreie Informationstechnik des Landes Nordrhein-Westfalen wenden.',
    ombudsman: 'Ombudsstelle für barrierefreie Informationstechnik NRW',
    home: 'Zur Startseite',
    // One entry per WCAG 2.2 criterion that okf/design/wcag.md marks [U] or with an open issue;
    // standards.test.ts (DS-A11Y-09) fails when the two differ.
    gaps: {
        c1_3_3: {
            title: '1.3.3 Sensorische Eigenschaften',
            note: 'Texte nennen einen Ort („links“) nur zusammen mit dem Namen des Elements; das wird bei der Durchsicht geprüft.',
        },
        c1_4_5: {
            title: '1.4.5 Bilder von Text',
            note: 'Die Plattform zeigt derzeit keine Bilder; Texte als Bild werden bei der Durchsicht ausgeschlossen.',
        },
        c1_4_13: {
            title: '1.4.13 Eingeblendete Inhalte bei Hover oder Fokus',
            note: 'Kurzinfos öffnen sich erst auf Druck, nicht beim Überfahren; eine automatische Prüfung folgt mit den ersten Hinweisfenstern.',
        },
        c2_2_1: {
            title: '2.2.1 Zeitbegrenzungen anpassbar',
            note: 'Eine Anmeldung läuft nach einer Zeit ab; vor dem Ablauf gibt es noch keine Warnung. Eingaben bleiben bei einem Fehler erhalten.',
        },
        c2_2_2: {
            title: '2.2.2 Pausieren, beenden, ausblenden',
            note: 'Es gibt keine sich selbst bewegenden Inhalte; neue Chatnachrichten sind der Inhalt des Chats. Geprüft bei der Durchsicht.',
        },
        c3_1_2: {
            title: '3.1.2 Sprache von Teilen',
            note: 'Fremdsprachige Abschnitte in Inhalten der Nutzenden lassen sich noch nicht auszeichnen; das kommt mit dem Wiki.',
        },
        c3_2_1: {
            title: '3.2.1 Bei Fokus',
            note: 'Kein Element wechselt die Seite, wenn es den Fokus erhält; geprüft bei der Durchsicht.',
        },
        c3_2_2: {
            title: '3.2.2 Bei Eingabe',
            note: 'Formulare werden nur mit einer Schaltfläche abgeschickt; geprüft bei der Durchsicht.',
        },
        c3_3_4: {
            title: '3.3.4 Fehlervermeidung (rechtlich, finanziell, Daten)',
            note: 'Es gibt keine rechtlichen oder finanziellen Vorgänge; Buchungen von Kapazität erhalten ein Rückgängig mit ihrer Funktion.',
        },
        c3_3_7: {
            title: '3.3.7 Redundante Einträge',
            note: 'Dass bereits eingegebene Angaben nicht erneut verlangt werden, wird noch nicht automatisch geprüft.',
        },
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        accessibility: typeof texts;
    }
}
