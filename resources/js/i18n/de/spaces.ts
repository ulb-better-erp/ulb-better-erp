// German UI texts of `spaces` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    team: 'Team: {team}',
    class: 'Vertraulichkeitsklasse {class}',
    sections: 'Services',
    noSections: 'Noch keine Services.',
    slots: 'Bereiche',
    noSlots: 'Noch keine Bereiche eingeschaltet.',
    draft: 'Projekt des Serviceentwurfs',
    draftLink: '{code} {name} · {segment} · Phase {phase}',
    board: 'Board',
    items: 'Arbeitselemente',
    desk: 'Anfragen',
    wiki: 'Wiki',
    files: 'Dateien',
    chat: 'Chat',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        spaces: typeof texts;
    }
}
