// German UI texts of `chat` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Chat',
    collapse: 'Chat einklappen',
    expand: 'Chat ausklappen',
    empty: 'Noch keine Nachrichten.',
    noSpace: 'Sie sehen noch keinen Raum. Der Chat gehört immer zu einem Raum.',
    loading: 'Lädt …',
    loadFailed: 'Der Chat konnte nicht geladen werden.',
    message: 'Nachricht',
    reply: 'Antwort im Thread {artifact}',
    send: 'Senden',
    thread: 'Thread {artifact}',
    threadCount: '{count} Nachrichten',
    threadOne: '1 Nachricht',
    older: 'Ältere Nachrichten laden',
    off: 'Der Chat ist in diesem Raum ausgeschaltet.',
    someone: 'Jemand aus dem Team',
    pageTitle: 'Chat – {space}',
    pageIntro:
        'Der Chat dieses Raums steht rechts in der Chat-Spalte. Threads zu Artefakten erscheinen dort als Blöcke, die Sie aufklappen.',
    switch: 'Raum-Chat oder Thread',
    mode: 'Raumchat oder Agent',
    modeSpace: 'Raumchat',
    spaceChat: 'Raum-Chat',
    prefill: 'Bezug {artifact} ins Eingabefeld',
    noArtifact: 'Diese Seite zeigt kein Artefakt. Nennen Sie eins: /thread WI-4',
    unknownCommand: 'Die Aktion /{name} gibt es nicht. /hilfe zeigt alle.',
    helpTitle: 'Aktionen im Eingabefeld:',
    help: {
        raum: 'öffnet den Raum-Chat',
        thread: 'öffnet den Thread zum angezeigten Artefakt',
        threadID: 'öffnet den Thread zu dieser Nummer, etwa WI-4',
        hilfe: 'zeigt diese Liste',
    },
    suggestions: 'Vorschläge',
    mentions: 'Erwähnungen',
    mentionsUnread: '{count} neue Erwähnungen',
    mentionsNone: 'Erwähnungen',
    mentionIn: '{author} in {space}',
    markRead: 'Als gelesen markieren',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        chat: typeof texts;
    }
}
