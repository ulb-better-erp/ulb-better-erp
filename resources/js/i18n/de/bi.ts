// German UI texts of `bi` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Auswertungen',
    intro: 'Auswertungen auf dem Gold-Layer, je Raum. Sichtbar ist nur, was Ihre Datenfreigabe erlaubt.',
    none: 'Noch keine Auswertungen, die Sie sehen dürfen.',
    open: 'Auswertung „{title}“ öffnen',
    version: 'Version {number}',
    newIn: 'Neue Auswertung in {space}',
    edit: 'Auswertung bearbeiten',
    back: 'Zurück zu den Auswertungen',
    filters: 'Filter',
    applyFilters: 'Filter anwenden',
    filterValue: 'Wert für {dimension}',
    tileStatus: {
        '404': 'Diese Kachel nutzt ein Modell, das Sie nicht sehen dürfen.',
        '422': 'Die Abfrage dieser Kachel ist ungültig.',
        '503': 'Das Data Warehouse ist gerade nicht erreichbar.',
        '504': 'Die Abfrage hat zu lange gedauert.',
        other: 'Diese Kachel konnte nicht geladen werden.',
    },
    chart: {
        label: 'Diagramm „{title}“',
        legend: 'Legende',
        data: 'Daten als Tabelle',
        empty: 'Keine Daten im gewählten Zeitraum.',
    },
    builder: {
        title: 'Auswertung zusammenstellen',
        intro: 'Stellen Sie eine Auswertung ohne Sprachmodell zusammen: Modell, Kennzahl und Darstellung wählen, prüfen, speichern.',
        dashboardTitle: 'Titel der Auswertung',
        space: 'Raum',
        tiles: 'Kacheln',
        noTiles: 'Noch keine Kachel.',
        removeTile: 'Kachel „{title}“ entfernen',
        newTile: 'Neue Kachel',
        tileTitle: 'Titel der Kachel',
        model: 'Modell',
        measure: 'Kennzahl',
        dimension: 'Gruppieren nach',
        grain: 'Zeitraster',
        kind: 'Darstellung',
        none: 'keine',
        addTile: 'Kachel hinzufügen',
        json: 'Für Fortgeschrittene: Beschreibung als Text',
        jsonField: 'Beschreibung der Auswertung',
        applyJson: 'Text übernehmen',
        jsonInvalid: 'Der Text ist keine gültige Beschreibung in geschweiften Klammern.',
        check: 'Prüfen und Vorschau',
        valid: 'Die Auswertung ist gültig.',
        save: 'Auswertung speichern',
        saveFailed: 'Speichern fehlgeschlagen: {message}',
        conflict:
            'Jemand hat die Auswertung inzwischen gespeichert. Laden Sie die Seite neu und übernehmen Sie Ihre Änderungen.',
        preview: 'Vorschau',
    },
    kinds: {
        kpi: 'Kennzahl',
        line: 'Linie',
        area: 'Fläche',
        bar: 'Balken',
        stacked_bar: 'Gestapelte Balken',
        scatter: 'Streudiagramm',
        pie: 'Kreis',
        table: 'Tabelle',
        heatmap: 'Heatmap',
    },
    grains: {
        day: 'Tag',
        week: 'Woche',
        month: 'Monat',
        quarter: 'Quartal',
        year: 'Jahr',
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        bi: typeof texts;
    }
}
