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
    clients: 'Meine KI-Clients',
    clientsIntro:
        'Ein KI-Client (etwa ein Assistent auf Ihrem Rechner) ruft die Plattform über MCP mit Ihren Rechten auf, aber nur bis zu der Klasse, für die sein Modell freigegeben ist.',
    tokenOnce: 'Zugangsschlüssel, wird nur jetzt angezeigt:',
    clientModel: 'Modell {model}, freigegeben bis {class}',
    revoked: 'widerrufen',
    revoke: 'Client {name} widerrufen',
    revokeShort: 'Widerrufen',
    noModels: 'Noch ist kein Modell für KI-Clients freigegeben.',
    clientName: 'Name des Clients',
    clientModelField: 'Modell',
    register: 'Client anlegen',
    failed: 'Das hat nicht geklappt: {message}',
};

export default texts;

declare module '../texts' {
    interface Texts {
        aiClearance: typeof texts;
    }
}
