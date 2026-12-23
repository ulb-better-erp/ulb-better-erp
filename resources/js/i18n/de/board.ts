// German UI texts of `board` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Board – {space}',
    columns: 'Spalten des Boards',
    wip: '{wip} Karten',
    overWip: 'über der WIP-Grenze',
    empty: 'Keine Karten.',
    open: '{ref} {title} öffnen',
    move: '{ref} verschieben',
    moveTo: '{ref} nach {target}',
    targets: 'Ziele für {ref}',
    pending: 'wird an GitLab übertragen',
    noMoveRight: 'Zum Verschieben fehlt Ihnen das Recht „gitlab_sync.items.write“ für dieses Team.',
    compact: 'Kompakte Karten',
    checklist: 'Checkliste {done}/{total}',
    lane: 'Zeile',
    laneCount: '{count} Karten',
    cell: 'Verbunden: {name}',
    queue: 'Prioritäten-Queue',
    rank: 'Platz {rank}',
    rankUp: '{ref} einen Platz höher',
    rankDown: '{ref} einen Platz tiefer',
    axis: 'Spalten aus: {fields}',
    unselected: 'nicht ausgewählt',
    copies: 'in {count} Spalten',
    setup: {
        open: 'Board einrichten',
        loading: 'Einstellungen werden geladen …',
        title: 'Board einrichten (Version {version})',
        columnsFrom: 'Spalten aus Feld',
        andField: 'und Feld',
        noField: 'Eigene Spalten',
        mode: 'Welche Werte',
        all: 'Alle Werte',
        manual: 'Ausgewählte Werte',
        subset: 'Spalten für',
        tupleSubset: 'Die Auswahl über mehrere Felder setzen Sie über REST oder MCP.',
        filter: 'Nur Karten mit Feld',
        filterValues: 'Erlaubte Werte',
        save: 'Definition speichern',
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        board: typeof texts;
    }
}
