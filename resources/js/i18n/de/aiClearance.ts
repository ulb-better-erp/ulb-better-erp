// German UI texts of `aiClearance` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Welche KI darf was',
    intro: 'Jedes Modell bekommt nur Inhalte bis zu der Vertraulichkeitsklasse, für die seine Anbindung freigegeben ist. Die Freigabe gilt für alle Modelle einer Anbindung; anheben müssen zwei Personen.',
    caption: 'Modelle und Klassen',
    model: 'Modell',
    kind: 'Anbindung',
    cleared: 'Freigegeben bis',
    mcpDoor: 'MCP-Clients',
    allowed: 'erlaubt',
    refused: 'nicht erlaubt',
    none: 'Noch ist kein KI-Modell angebunden.',
};

export default texts;

declare module '../texts' {
    interface Texts {
        aiClearance: typeof texts;
    }
}
