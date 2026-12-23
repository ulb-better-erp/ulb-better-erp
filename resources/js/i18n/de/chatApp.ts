// German UI texts of `chatApp` (UX-06): the chat as an installable app (CHT-11).
const texts = {
    title: 'Chat',
    space: 'Raum',
    noSpace: 'Sie sehen noch keinen Raum. Der Chat gehört immer zu einem Raum.',
    openPlatform: 'Plattform im Browser öffnen',
    openAsApp: 'Als App öffnen',
    notify: 'Benachrichtigungen erlauben',
    notifyOn: 'Benachrichtigungen sind an',
    notifyDenied: 'Benachrichtigungen sind im Browser gesperrt',
    mentionTitle: '{author} in {space}',
    offlineHint: 'Ohne Verbindung zeigt die App keine Nachrichten.',
};
export default texts;

declare module '../texts' {
    interface Texts {
        chatApp: typeof texts;
    }
}
