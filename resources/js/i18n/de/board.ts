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
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        board: typeof texts;
    }
}
